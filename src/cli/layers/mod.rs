//! Direct HDR handoff. A completed beauty file commits one triplet, and
//! manifest.json is published only after the requested sequence succeeds.
mod exr;

use super::{
    Shot,
    args::Visual,
    compact,
    output::{self, at},
};
use crate::review;
use clap::Args;
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};
use strikeframe::{
    render::{HdrFrame, HdrRenderer},
    scene::{Backdrop, Result},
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
from the first missing beauty index in a fresh directory."#;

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
                let error = format!("--frames expects FIRST..LAST within 0..{last}, or FIRST..");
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
        let s = &shot.scene;
        let view = self.visual.camera.view(s, false, &input.set)?;
        let times = self.times(&shot)?;
        let sequence = self.all_frames || self.frames.is_some();
        let first = times[0].0 as i32;
        let out = &self.out;
        let mut renderer = HdrRenderer::new(s, view)?;
        output::empty_dir(out)?;
        for pass in ["base", "bloom", "beauty"] {
            let dir = out.join(pass);
            fs::create_dir(&dir).map_err(|e| at(&dir, e))?;
        }

        let mut frames = Vec::with_capacity(times.len());
        let mut peak = 0_f32;
        for (index, t) in times {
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
            peak = peak.max(rgb_peak);
            let name = format!("{index:05}.exr");
            let save = |pass: &str, pixels: &[_]| {
                let path = out.join(pass).join(&name);
                publish(&path, |file| exr::write(file, view.size, pixels))
            };
            save("base", &base)?;
            save("bloom", &bloom)?;
            for (p, glow) in base.iter_mut().zip(bloom) {
                *p += glow;
            }
            save("beauty", &base)?;
            frames.push(json!({"index":index, "time_s":t, "peak_rgb":rgb_peak,
                "beauty":format!("beauty/{name}"), "base":format!("base/{name}"), "bloom":format!("bloom/{name}")}));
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
