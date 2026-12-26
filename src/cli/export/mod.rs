mod sprites;
use sprites::Atlas;

use super::{
    args::{Bundle, FileOutput, Work},
    output::{self, Staging, at},
    shot::Shot,
};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};
use strike_sound::{self as sound, SAMPLE_RATE};
use strikeframe::{
    render::{Engine, View},
    scene::{Backdrop, Result, Scene},
};

// A direct export renders on demand. A job supplies the same writer with
// verified, lossless frames and can pause during the final assembly.
pub(crate) trait Frames {
    fn stopped(&self) -> Result<bool> {
        Ok(false)
    }

    fn rgba(&mut self, s: &Scene, view: View, i: u32) -> Result<Vec<u8>>;

    fn png(&mut self, s: &Scene, view: View, i: u32, path: &Path) -> Result<()> {
        let (w, h) = view.size;
        strike_media::png(path, w, h, &self.rgba(s, view, i)?)
    }
}

impl Frames for Engine {
    fn rgba(&mut self, s: &Scene, view: View, i: u32) -> Result<Vec<u8>> {
        self.frame(s, i as f32 / s.fps as f32, view)
    }
}

enum Target {
    Movie { silent: bool },
    Sprites { atlas: Option<Atlas>, wav: bool },
}

pub(crate) struct Export {
    pub view: View,
    out: PathBuf,
    target: Target,
}

const MOVIES: &[&str] = &["avi", "apng", "gif", "mp4", "mov", "webm"];

impl Export {
    // The durable runner already materialized the edited scene. Supply the
    // original edit keys to Camera::view for conflict checks and atlas sizing.
    pub(crate) fn parse(args: &[String], s: &Scene, edits: &[String]) -> Result<Self> {
        match super::parse_work(args)? {
            Work::Render {
                visual,
                file,
                silent,
            } => Self::movie(s, visual.camera.view(s, false, edits)?, &file.out, silent),
            Work::Sequence(b) => Self::sprites(s, &b, None, edits),
            Work::Atlas {
                bundle,
                columns,
                padding,
            } => Self::sprites(s, &bundle, Some((columns, padding)), edits),
            _ => Err("expected render, sequence or atlas".into()),
        }
    }

    fn movie(s: &Scene, view: View, path: &Path, silent: bool) -> Result<Self> {
        let ext = output::extension(path);
        if !MOVIES.contains(&ext.as_str()) {
            return Err(format!("expected .{} output", MOVIES.join(", .")));
        }
        if view.bg == Backdrop::Clear && matches!(ext.as_str(), "avi" | "mp4") {
            return Err(format!(
                ".{ext} is opaque. Use .mov, .webm or .apng for transparency, or -s scene.bg=black"
            ));
        }
        if ext == "gif" && s.fps > 100 {
            return Err("GIF supports up to 100 fps".into());
        }
        let silent = silent || matches!(ext.as_str(), "apng" | "gif") || s.sounds.is_empty();
        Ok(Self {
            view,
            out: path.into(),
            target: Target::Movie { silent },
        })
    }

    fn sprites(
        s: &Scene,
        b: &Bundle,
        grid: Option<(Option<u32>, u32)>,
        edits: &[String],
    ) -> Result<Self> {
        let view = b.visual.camera.view(s, grid.is_some(), edits)?;
        let atlas = grid
            .map(|(cols, pad)| Atlas::layout(view.size, s.frame_count(), cols, pad))
            .transpose()?;
        Ok(Self {
            view,
            out: b.out.clone(),
            target: Target::Sprites { atlas, wav: b.wav },
        })
    }

    pub(crate) fn write(self, frames: &mut impl Frames, s: &Scene) -> Result<Option<Value>> {
        match self.target {
            Target::Movie { silent } => write_movie(frames, s, self.view, &self.out, silent),
            Target::Sprites { atlas, wav } => {
                sprites::write(frames, s, self.view, &self.out, atlas, wav)
            }
        }
    }

    fn direct(self, engine: &mut Engine, s: &Scene) -> Result<Value> {
        let mut checked;
        let s = if self.view.bg == Backdrop::Plate
            && let Some(plate) = &s.plate
        {
            checked = s.clone();
            checked.plate = Some(plate.checked(&s.base)?);
            &checked
        } else {
            s
        };
        self.write(engine, s)?
            .ok_or_else(|| "export stopped".into())
    }
}

pub(super) fn bundle(
    engine: &mut Engine,
    s: &Scene,
    b: &Bundle,
    grid: Option<(Option<u32>, u32)>,
) -> Result<Value> {
    Export::sprites(s, b, grid, &b.visual.input.set)?.direct(engine, s)
}

pub(super) fn movie(
    engine: &mut Engine,
    shot: &Shot,
    view: View,
    file: &FileOutput,
    silent: bool,
) -> Result<Value> {
    let s = &shot.scene;
    output::prepare(&file.out, MOVIES, file.force, &shot.inputs())?;
    Export::movie(s, view, &file.out, silent)?.direct(engine, s)
}

// Read the already-computed mix report. No second audio render for status.
fn mix_levels(out: &mut Value, r: &sound::MixReport) {
    out["peak_db"] = json!(r.peak_db);
    for (name, n) in [
        ("limited_frames", r.limited_frames),
        ("clipped_frames", r.clipped_frames),
        ("pre_limit_clipped_frames", r.pre_limit_clipped_frames),
    ] {
        if n > 0 {
            out[name] = json!(n);
        }
    }
    let short: Vec<_> = r
        .cues
        .iter()
        .filter(|c| c.truncated)
        .map(|c| &c.id)
        .collect();
    if !short.is_empty() {
        out["truncated"] = json!(short);
    }
}

fn write_movie(
    source: &mut impl Frames,
    s: &Scene,
    view: View,
    path: &Path,
    silent: bool,
) -> Result<Option<Value>> {
    let frames = s.frame_count();
    let (w, h) = view.size;
    let flatten = view.bg.has_alpha() && matches!(output::extension(path).as_str(), "avi" | "mp4");
    let mut report = json!({"out":path,"size":[w,h],"frames":frames,"fps":s.fps,
        "audio":!silent,"transparent":view.bg.has_alpha() && !flatten});
    if flatten {
        report["matte"] = json!("black");
    }
    let audio = if silent {
        vec![]
    } else {
        let mix = sound::mix(&s.sounds, s.duration, &s.base)?;
        mix_levels(&mut report, &mix.report);
        mix.samples
    };
    let mut movie = strike_media::Movie::new(path, w, h, s.fps, frames, &audio)?;
    for i in 0..frames {
        if source.stopped()? {
            return Ok(None);
        }
        movie.push(&source.rgba(s, view, i)?)?;
    }
    movie.finish()?;
    Ok(Some(report))
}

pub(super) fn audio(shot: &Shot, file: &FileOutput, stems: Option<&Path>) -> Result<Value> {
    let s = &shot.scene;
    output::prepare(&file.out, &["wav"], file.force, &shot.inputs())?;
    let mut shared_dir = false;
    if let Some(dir) = stems {
        if dir.file_name() == file.out.file_name()
            && output::parent(dir).canonicalize().ok()
                == output::parent(&file.out).canonicalize().ok()
        {
            return Err("the master WAV and --stems directory need different paths".into());
        }
        output::empty_dir(dir)?;
        if dir.canonicalize().map_err(|e| at(dir, e))?
            == output::parent(&file.out)
                .canonicalize()
                .map_err(|e| at(&file.out, e))?
        {
            let master = file.out.file_stem().unwrap().to_string_lossy();
            if s.sounds.iter().any(|c| c.id.eq_ignore_ascii_case(&master)) {
                return Err(at(
                    &file.out,
                    "master WAV would overwrite a stem. Choose another name",
                ));
            }
            shared_dir = true;
        }
        if s.sounds.is_empty() {
            return Err("no active cues for --stems".into());
        }
    }
    let mix = sound::mix(&s.sounds, s.duration, &s.base)?;
    let r = &mix.report;
    let mut report = json!({"out":file.out,"sample_rate":SAMPLE_RATE,"frames":r.frames,"peak_db":r.peak_db,
        "rms_db":r.rms_db,"limited_frames":r.limited_frames,"clipped_frames":r.clipped_frames,
        "truncated":r.cues.iter().filter(|c|c.truncated).map(|c|&c.id).collect::<Vec<_>>()});
    if let Some(dir) = stems {
        let stage = Staging::new(dir)?;
        for cue in &s.sounds {
            let path = stage.path().join(format!("{}.wav", cue.id));
            let samples = sound::stem(cue, s.duration, &s.base)?;
            let wav =
                File::create_new(&path).map_err(|e| at(&dir.join(format!("{}.wav", cue.id)), e))?;
            float_wav(BufWriter::new(wav), &samples).map_err(|e| at(dir, e))?;
        }
        if shared_dir {
            strike_media::wav(
                &stage.path().join(file.out.file_name().unwrap()),
                &mix.samples,
            )?;
        }
        stage.publish(dir)?;
        report["stems"] =
            json!({"dir":dir,"count":s.sounds.len(),"format":"float32","pre_limiter":true});
    }
    if !shared_dir {
        strike_media::wav(&file.out, &mix.samples)?;
    }
    Ok(report)
}

// Pre-master cues can exceed full scale. IEEE float WAV preserves their exact
// amplitudes so summing unmodified stems reconstructs the pre-limiter bus.
fn float_wav(mut w: impl Write, frames: &[[f32; 2]]) -> io::Result<()> {
    let count = u32::try_from(frames.len()).map_err(io::Error::other)?;
    let bytes = count
        .checked_mul(8)
        .filter(|&n| n <= u32::MAX - 50)
        .ok_or_else(|| io::Error::other("stem exceeds RIFF size"))?;
    w.write_all(b"RIFF")?;
    w.write_all(&(bytes + 50).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&18u32.to_le_bytes())?;
    w.write_all(&3u16.to_le_bytes())?;
    w.write_all(&2u16.to_le_bytes())?;
    w.write_all(&SAMPLE_RATE.to_le_bytes())?;
    w.write_all(&(SAMPLE_RATE * 8).to_le_bytes())?;
    w.write_all(&8u16.to_le_bytes())?;
    w.write_all(&32u16.to_le_bytes())?;
    w.write_all(&0u16.to_le_bytes())?;
    w.write_all(b"fact")?;
    w.write_all(&4u32.to_le_bytes())?;
    w.write_all(&count.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&bytes.to_le_bytes())?;
    for chan in frames.iter().flatten() {
        w.write_all(&chan.to_le_bytes())?
    }
    w.flush()
}

#[test]
fn stem_preserves_peaks_above_full_scale() {
    let mut data = vec![];
    float_wav(&mut data, &[[2.5, -1.25]]).unwrap();
    assert_eq!(data.len(), 66);
    assert_eq!(&data[4..8], &58u32.to_le_bytes());
    assert_eq!(&data[20..22], &3u16.to_le_bytes());
    assert_eq!(&data[58..62], &2.5f32.to_le_bytes());
    assert_eq!(&data[62..], &(-1.25f32).to_le_bytes());
}
