//! Materialize a normal, portable scene. Only movie decoding needs FFmpeg.
mod decoder;
mod movie;
mod wav;

use super::output::{self, Staging, at};
use clap::Args;
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};
use strikeframe::{
    render::checked_plate_png,
    scene::{self, Document, Result, Scene},
};

pub(super) const HELP: &str = r#"Examples
  fx import clip.mp4 --from 500ms --dur 2s --fps 30 --size 600x400 -o take
  fx frame take/scene.fx -a 12f -o proof.png
  fx import still.png --dur 3s -o still
  fx import sound.wav --from 100ms -o bed

Movies require FFmpeg with fd: and framecrc (set FX_FFMPEG or use PATH).
Use a local MP4, MOV, AVI or WebM with a video track. The first picture
track sets the length. The first mono or stereo track follows its clock.
Times accept seconds, ms or frames at output fps. Movie lengths round to
the nearest whole frame. Limit 60s and 4096 plate frames. Move the entire
directory together. The scene and its PNGs and WAV work offline."#;

#[derive(Args)]
pub(super) struct Import {
    /// One regular local file. Prefix a leading dash with ./ or use -- before the path
    file: PathBuf,
    /// New or empty directory for scene.fx and the selected media
    #[arg(short, long, value_name = "DIR")]
    out: PathBuf,
    /// Start on the source clock, e.g. 1.5s, 120ms or 5f
    #[arg(long, value_name = "TIME")]
    from: Option<String>,
    /// Selection length, e.g. 2s or 30f. Default to the remainder or 2s for a still
    #[arg(long, value_name = "TIME")]
    dur: Option<String>,
    /// Integer frame rate, default nearest movie rate or 60
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=240))]
    fps: Option<u32>,
    /// Stretch to these dimensions. Default to the decoded picture size
    #[arg(long, value_name = "WIDTHxHEIGHT")]
    size: Option<String>,
    /// Skip movie audio
    #[arg(long)]
    no_audio: bool,
}

struct Selection {
    size: (u32, u32),
    fps: u32,
    from: f32,
    dur: Option<f32>,
}

struct Take {
    selection: Selection,
    length: String,
    plate: Option<String>,
    audio: bool,
    source: Value,
}

impl Import {
    fn selection(&self, native: (u32, u32), rate: u32) -> Result<Selection> {
        let fps = self.fps.unwrap_or(rate);
        if !(1..=240).contains(&fps) {
            return Err("movie rate outside 1..240 fps. Choose an integer --fps".into());
        }
        let time = |v: &str| scene::seconds(v, fps);
        let from = self.from.as_deref().map(time).transpose()?.unwrap_or(0.);
        if from < 0. {
            return Err("--from must be nonnegative".into());
        }
        let dur = self.dur.as_deref().map(time).transpose()?;
        if dur.is_some_and(|t| !(0.01..=60.).contains(&t)) {
            return Err("--dur must be 10ms to 60s".into());
        }
        let size = match &self.size {
            Some(s) => scene::size(s)?,
            None => scene::size(&format!("{}x{}", native.0, native.1))
                .map_err(|e| format!("{e}. Set --size WIDTHxHEIGHT"))?,
        };
        Ok(Selection {
            size,
            fps,
            from,
            dur,
        })
    }

    fn still(&self, dir: &Path) -> Result<Take> {
        if self.from.is_some() {
            return Err("a still has no start offset. Omit --from".into());
        }
        let png = checked_plate_png(&self.file)?;
        // The plate decoder has already validated the signature, IHDR and pixels.
        let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
        let selection = self.selection((width, height), 60)?;
        let path = dir.join("still.png");
        fs::write(&path, png).map_err(|e| at(&path, e))?;
        Ok(Take {
            length: format!("{}s", selection.dur.unwrap_or(2.)),
            selection,
            plate: Some("still.png".into()),
            audio: false,
            source: json!({"size":[width,height]}),
        })
    }

    pub(super) fn run(self) -> Result<Value> {
        let path = self.file.to_string_lossy();
        if path.contains("://") || path.starts_with("//") || path.starts_with(r"\\") || path == "-"
        {
            return Err("import needs a regular local file, without a URL or stdin".into());
        }
        let ext = output::extension(&self.file);
        let mib: u64 = match ext.as_str() {
            "png" => 64,
            "wav" => 256,
            "mp4" | "mov" | "avi" | "webm" => 1024,
            _ => return Err("use a local .mp4, .mov, .avi, .webm, still .png or .wav".into()),
        };
        let meta = self
            .file
            .symlink_metadata()
            .map_err(|e| at(&self.file, e))?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > mib << 20 {
            return Err(at(
                &self.file,
                format!("expected a regular file of 1 byte to {mib} MiB"),
            ));
        }
        // Do not create an empty destination on decoding failure.
        match self.out.symlink_metadata() {
            Ok(_) => output::empty_dir(&self.out)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(at(&self.out, e)),
        }
        let stage = Staging::new(&self.out)?;
        let dir = stage.path();
        let take = match ext.as_str() {
            "png" => self.still(dir)?,
            _ => {
                let input = File::open(&self.file).map_err(|e| at(&self.file, e))?;
                if ext == "wav" {
                    self.wav(input, dir)?
                } else {
                    self.movie(input, dir, &ext)?
                }
            }
        };
        let Selection {
            size: (w, h),
            fps,
            from,
            dur,
        } = take.selection;
        let length = take.length;
        let mut text = format!("scene \"Import\" size={w}x{h} fps={fps} dur={length}");
        if let Some(plate) = take.plate {
            text.push_str(&format!("\nplate back path={plate}\n"));
        } else {
            text.push_str(" bg=clear\n");
        }
        if take.audio {
            text.push_str(&format!("sfx bed sample path=audio.wav dur={length}\n"));
        }
        let scene = Scene::compile(&Document::parse(&text)?, dir)?;
        if let Some(plate) = &scene.plate {
            plate.preflight(dir)?;
        }
        let path = dir.join("scene.fx");
        fs::write(&path, text).map_err(|e| at(&path, e))?;
        let mut reply = json!({
            "scene":self.out.join("scene.fx"), "size":[w,h], "fps":fps,
            "frames":scene.frame_count(), "duration":scene.duration,
            "from":from, "audio":take.audio, "source":take.source,
        });
        if dur.is_some_and(|t| t != scene.duration) {
            reply["requested_duration"] = json!(dur);
        }
        stage.publish(&self.out)?;
        Ok(reply)
    }
}
