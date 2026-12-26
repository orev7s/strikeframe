//! Shared HDR handoff. A completed beauty file commits one triplet, and
//! manifest.json is published only after the requested sequence succeeds.
mod exr;

use super::{
    Shot,
    args::{Cli, Command, Visual},
    compact,
    output::{self, at},
};
use crate::review;
use clap::{Args, Parser};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};
use strikeframe::{
    render::{HdrFrame, HdrRenderer, View},
    scene::{Backdrop, Document, Result, Scene},
};
use tempfile::NamedTempFile;

pub(super) const HELP: &str = r#"Examples
  fx layers shot.fx -a hit,hit+2f --transparent -o contact
  fx layers shot.fx --all-frames --samples 3 -o motion
  fx layers shot.fx --frames 32.. --samples 3 -o remaining

Open a beauty EXR as Linear Rec.709, Premultiplied. Or add bloom to
base with no clamp or alpha weighting. Emission can have RGB at zero alpha.
PNG plates require --transparent, which omits placement and the plate.
Sequences keep original numbers. See manifest.json for Blender Image node
timing (Start 1, Offset -1 for --all-frames). If interrupted, use --frames
from the first missing beauty index in a fresh directory. For automatic
recovery put layers in a run or batch plan. See fx help run."#;

#[derive(Args)]
pub(super) struct Layers {
    #[command(flatten)]
    visual: Visual,
    /// Up to 64 instants like 0,hit,31f..36f,end. Default matches fx frame
    #[arg(short, long, value_delimiter = ',', value_name = "TIMES")]
    at: Vec<String>,
    /// Export the full animation at scene fps
    #[arg(long, conflicts_with = "at")]
    all_frames: bool,
    /// Inclusive zero-based frame indices, e.g. 30..47 or 30.. to the end
    #[arg(long, conflicts_with_all = ["at", "all_frames"], value_name = "FIRST..LAST")]
    frames: Option<String>,
    /// New or empty directory for the EXR sequences and manifest.json
    #[arg(short, long, value_name = "DIR")]
    out: PathBuf,
}

impl Layers {
    fn times(&self, shot: &Shot) -> Result<Vec<(u32, f32)>> {
        let s = &shot.scene;
        if self.all_frames || self.frames.is_some() {
            let last = s.frame_count() - 1;
            let (start, end) = if let Some(range) = &self.frames {
                let error =
                    format!("--frames {range:.64}: use FIRST..LAST within 0..{last}, or FIRST..");
                let (a, b) = range.split_once("..").ok_or(&error)?;
                let a = a.parse::<u32>().map_err(|_| &error)?;
                let b = if b.is_empty() {
                    last
                } else {
                    b.parse::<u32>().map_err(|_| &error)?
                };
                if a > b || b > last {
                    return Err(error);
                }
                (a, b)
            } else {
                (0, last)
            };
            return Ok((start..=end)
                .map(|i| (i, i as f32 / s.fps as f32))
                .collect());
        }
        if self.at.is_empty() {
            return Ok(vec![(0, shot.default_time())]);
        }
        Ok((0..).zip(review::times(s, &self.at, s.duration)?).collect())
    }

    pub(super) fn run(self) -> Result<Value> {
        let input = &self.visual.input;
        let shot = Shot::read(&input.file, &input.set)?;
        let export = self.prepare(shot, &input.set)?;
        let mut renderer = export.begin()?;
        let peaks = (0..export.count())
            .map(|slot| export.frame(slot).render(&mut renderer))
            .collect::<Result<Vec<_>>>()?;
        drop(renderer);
        export.finish(&peaks)
    }

    fn prepare(&self, shot: Shot, edits: &[String]) -> Result<Export> {
        let view = self.visual.camera.view(&shot.scene, false, edits)?;
        let times = self.times(&shot)?;
        // Plan preflight must not allocate a camera plate for every shot.
        if view.bg == Backdrop::Plate {
            return Err("PNG plates composite in display space. Use --transparent for unplaced HDR effects and composite the plate separately".into());
        }
        Ok(Export {
            scene: shot.scene,
            view,
            times,
            sequence: self.all_frames || self.frames.is_some(),
            out: self.out.clone(),
        })
    }
}

pub(crate) const PLANES: [&str; 3] = ["base", "bloom", "beauty"];

fn filenames(index: u32) -> [String; 3] {
    PLANES.map(|plane| format!("{plane}/{index:05}.exr"))
}

pub(crate) struct Export {
    pub scene: Scene,
    view: View,
    times: Vec<(u32, f32)>,
    sequence: bool,
    out: PathBuf,
}

pub(crate) struct Frame {
    pub index: u32,
    pub time: f32,
    pub paths: [PathBuf; 3],
    size: (u32, u32),
}

impl Frame {
    pub fn render(&self, renderer: &mut HdrRenderer<'_>) -> Result<f32> {
        let (index, t) = (self.index, self.time);
        let HdrFrame { mut base, bloom } = renderer
            .frame(t)
            .map_err(|e| format!("frame {index} at {t}s: {e}"))?;
        let mut rgb_peak = 0_f32;
        for (&a, &b) in base.iter().zip(&bloom) {
            let pixel = a + b;
            if !pixel.is_finite() {
                return Err(format!(
                    "frame {index} at {t}s: non-finite HDR output. Reduce power or stacked multiplication"
                ));
            }
            rgb_peak = rgb_peak.max(pixel.truncate().max_element());
        }
        let save =
            |path: &Path, pixels: &[_]| publish(path, |file| exr::write(file, self.size, pixels));
        let [base_path, bloom_path, beauty_path] = &self.paths;
        save(base_path, &base)?;
        save(bloom_path, &bloom)?;
        for (p, glow) in base.iter_mut().zip(bloom) {
            *p += glow;
        }
        save(beauty_path, &base)?;
        Ok(rgb_peak)
    }
}

impl Export {
    // Jobs materialize edits and rebase assets first. Use the same parser and
    // default shot time as a direct command, without reopening the input.
    pub fn planned(doc: &Document, flags: &[String], edits: &[String], out: &Path) -> Result<Self> {
        // A receipt stores this component three times per selected frame.
        if out.file_name().is_some_and(|name| name.len() > 255) {
            return Err("use a layers output name of at most 255 bytes".into());
        }
        let args = ["fx", "layers", "scene.fx"]
            .into_iter()
            .chain(flags.iter().map(String::as_str))
            .chain(["--out", out.to_str().ok_or("expected UTF-8 output path")?]);
        let cli = Cli::try_parse_from(args).map_err(|e| e.to_string().trim().to_owned())?;
        let Command::Layers(layers) = cli.command else {
            unreachable!()
        };
        layers.prepare(
            Shot::compile(&out.with_file_name("scene.fx"), doc, &[])?,
            edits,
        )
    }

    pub fn count(&self) -> u32 {
        // At most 64 picks or 60 seconds at 240 fps.
        self.times.len() as u32
    }

    pub fn frame(&self, slot: u32) -> Frame {
        let (index, time) = self.times[slot as usize];
        let paths = filenames(index).map(|file| self.out.join(file));
        Frame {
            index,
            time,
            paths,
            size: self.view.size,
        }
    }

    pub fn begin(&self) -> Result<HdrRenderer<'_>> {
        let renderer = HdrRenderer::new(&self.scene, self.view)?;
        output::empty_dir(&self.out)?;
        for pass in PLANES {
            let dir = self.out.join(pass);
            fs::create_dir(&dir).map_err(|e| at(&dir, e))?;
        }
        Ok(renderer)
    }

    pub fn finish(&self, peaks: &[f32]) -> Result<Value> {
        if peaks.len() != self.times.len() {
            return Err("incomplete HDR sequence".into());
        }
        let (s, view, sequence, out) = (&self.scene, self.view, self.sequence, &self.out);
        let first = self.times[0].0 as i32;
        let peak = peaks.iter().copied().fold(0_f32, f32::max);
        let mut frames = Vec::with_capacity(self.times.len());
        for (&(index, t), &rgb_peak) in self.times.iter().zip(peaks) {
            let [base, bloom, beauty] = filenames(index);
            frames.push(json!({"index":index, "time_s":t, "peak_rgb":rgb_peak,
                "beauty":beauty, "base":base, "bloom":bloom}));
        }
        let background = match view.bg {
            Backdrop::Clear => json!("clear"),
            Backdrop::Stage => json!("stage"),
            Backdrop::Blocky => json!("blocky"),
            Backdrop::Solid(rgb) => json!(rgb.to_array()),
            Backdrop::Plate => unreachable!(),
        };
        let mut meta = json!({
            "version":1, "name":s.name, "fps":s.fps, "duration_s":s.duration, "marks":s.marks,
            "size":view.size, "reverse":view.reverse, "background":background, "bloom":s.bloom,
            "samples":view.samples, "shutter":view.shutter, "origin":"top-left",
            "format":"OpenEXR FLOAT RGBA ZIP", "color_space":"Linear Rec.709", "alpha":"premultiplied",
            "sequence":sequence, "frame_count":frames.len()
        });
        let count = frames.len();
        if sequence {
            // Blender numbers image sequence files from one plus the offset.
            // Place source frame zero at scene frame one, even for subranges.
            meta["blender"] = json!({"frame_start":first+1, "frame_offset":first-1,
                "frame_duration":count});
        }
        meta["frames"] = Value::Array(frames);
        compact(&mut meta);
        let manifest = out.join("manifest.json");
        publish(&manifest, |file| {
            let mut output = BufWriter::new(file);
            serde_json::to_writer(&mut output, &meta)?;
            output.flush()
        })?;
        Ok(
            json!({"out":out, "manifest":manifest, "frames":count, "size":view.size, "peak_rgb":peak}),
        )
    }
}

fn publish(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> Result<()> {
    let mut tmp = NamedTempFile::new_in(output::parent(path)).map_err(|e| at(path, e))?;
    write(tmp.as_file_mut()).map_err(|e| at(path, e))?;
    tmp.persist_noclobber(path).map_err(|e| at(path, e))?;
    Ok(())
}
