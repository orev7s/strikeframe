use super::{
    Import, Selection, Take,
    decoder::{Decoder, bounded, error},
    output::at,
    wav,
};
use serde_json::json;
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};
use strike_sound::SAMPLE_RATE;
use strikeframe::scene::{MAX_PLATE_BYTES, MAX_PLATE_FRAMES, Result};

struct StreamInfo {
    size: (u32, u32),
    rate: (u32, u32),
    video_start: f64,
    audio: Option<(u16, f64)>,
}

impl Decoder<'_> {
    // A single decoded picture and audio sample supply machine-readable
    // headers and PTS. Avoid parsing human stderr or requiring ffprobe.
    fn probe(&mut self, options: &Import) -> Result<StreamInfo> {
        let mut args = vec![
            "-map",
            "0:V:0",
            "-vf",
            "trim=end_frame=1",
            "-fps_mode",
            "passthrough",
            "-c:v",
            "rawvideo",
            "-threads:v",
            "1",
        ];
        if !options.no_audio {
            args.extend([
                "-map",
                "0:a:0?",
                "-af",
                "atrim=end_sample=1",
                "-c:a",
                "pcm_f32le",
            ]);
        }
        args.extend(["-avoid_negative_ts", "disabled", "-f", "framecrc"]);
        let header = self.read(&args, |out| bounded(out, 8192))?;
        let header = std::str::from_utf8(&header).map_err(error)?;
        let field = |name: &str| {
            header.lines().find_map(|line| line.strip_prefix(name)).map(str::trim)
                .ok_or_else(|| format!("missing {name} in FFmpeg framecrc. Use a movie with a decodable video track"))
        };
        let pair = |name: &str, sep: char| -> Result<(u32, u32)> {
            let (x, y) = field(name)?
                .split_once(sep)
                .ok_or("invalid FFmpeg framecrc header")?;
            Ok((x.parse().map_err(error)?, y.parse().map_err(error)?))
        };
        let start = |stream: &str, tb: (u32, u32)| -> Result<f64> {
            if tb.0 == 0 || tb.1 == 0 {
                return Err("invalid source timebase".into());
            }
            let pts = header
                .lines()
                .find_map(|line| {
                    line.trim()
                        .strip_prefix(stream)?
                        .split(',')
                        .nth(1)? // PTS follows DTS after removing the stream index.
                        .trim()
                        .parse::<i64>()
                        .ok()
                })
                .ok_or("missing decoded video or audio. Check the file or try --no-audio")?;
            Ok(pts as f64 * f64::from(tb.0) / f64::from(tb.1))
        };
        let size = pair("#dimensions 0:", 'x')?;
        if size.0 == 0 || size.1 == 0 || size.0.max(size.1) > 4096 || size.0 * size.1 > 9_000_000 {
            return Err(
                "movie dimensions exceed 4096 per axis or 9 MP. Resize the source first".into(),
            );
        }
        let (x, y) = pair("#sar 0:", '/')?;
        if x != 0 && x != y && options.size.is_none() {
            return Err(format!(
                "non-square movie pixels ({x}:{y}). Specify the display --size WIDTHxHEIGHT"
            ));
        }
        let (den, num) = pair("#tb 0:", '/')?;
        let video_start = start("0,", (den, num))?;
        let audio = if field("#media_type 1:").is_ok() {
            let channels = match field("#channel_layout_name 1:")? {
                "mono" | "1 channels" => 1,
                "stereo" | "2 channels" => 2,
                _ => return Err("use mono or stereo audio, or pass --no-audio".into()),
            };
            Some((channels, start("1,", pair("#tb 1:", '/')?)?))
        } else {
            None
        };
        Ok(StreamInfo {
            size,
            rate: (num, den),
            video_start,
            audio,
        })
    }

    fn frames(&mut self, dir: &Path, sel: &Selection, offset: u64) -> Result<u32> {
        let (w, h) = sel.size;
        let fps = sel.fps;
        let max = MAX_PLATE_FRAMES.min(60 * fps);
        let requested = sel.dur.map(|d| ((d * fps as f32).round() as u32).max(1));
        let limit = "movie exceeds 60s or 4096 frames. Use --from and --dur or a lower --fps";
        if requested.is_some_and(|n| n > max) {
            return Err(limit.into());
        }
        let count = requested.unwrap_or(max + 1).to_string();
        let frames = dir.join("frames");
        fs::create_dir(&frames).map_err(|e| at(&frames, e))?;
        // Shift by the same sample count as the audio trim. Keep stream
        // offsets. fps pads a late first picture and drops negative PTS.
        let filter = format!(
            "settb=1/{SAMPLE_RATE},setpts=PTS-{offset},fps=fps={fps}:start_time=0:round=near,scale={w}:{h}"
        );
        let args = [
            "-map",
            "0:V:0",
            "-vf",
            &filter,
            "-frames:v",
            &count,
            "-fps_mode",
            "passthrough",
            "-pix_fmt",
            "rgba",
            "-threads:v",
            "1",
            "-f",
            "rawvideo",
        ];
        let actual = self.read(&args, |pipe| {
            let mut pixels = vec![0; (w * h * 4) as usize];
            let mut png = Vec::new();
            let mut total = 0u64;
            let mut n = 0;
            while pipe.read(&mut pixels[..1]).map_err(error)? != 0 {
                if n == max || requested == Some(n) {
                    return Err(limit.into());
                }
                pipe.read_exact(&mut pixels[1..])
                    .map_err(|e| format!("incomplete video frame {n}: {e}"))?;
                png.clear();
                strike_media::write_png(&mut png, w, h, &pixels)?;
                total += png.len() as u64;
                if total > MAX_PLATE_BYTES {
                    return Err("decoded plate exceeds 4 GiB. Reduce --size, --fps or --dur".into());
                }
                let file = frames.join(format!("{n:05}.png"));
                fs::write(&file, &png).map_err(|e| at(&file, e))?;
                n += 1;
            }
            Ok(n)
        })?;
        if actual == 0 || requested.is_some_and(|n| actual != n) {
            return Err(format!(
                "only {actual} frames available. Reduce --from or --dur"
            ));
        }
        if (actual as f32 / fps as f32) < 0.01 {
            return Err("movie selection must last at least 10ms".into());
        }
        Ok(actual)
    }

    fn audio(&mut self, dir: &Path, channels: u16, offset: u64, frames: usize) -> Result<()> {
        let end = offset + frames as u64;
        let filter = format!(
            "aresample={SAMPLE_RATE}:async=1:first_pts=0,atrim=start_sample={offset}:end_sample={end}"
        );
        let args = [
            "-map",
            "0:a:0",
            "-af",
            &filter,
            "-ac",
            &channels.to_string(),
            "-c:a",
            "pcm_f32le",
            "-f",
            "f32le",
        ];
        let data = self.read(&args, |pipe| {
            bounded(pipe, frames * 4 * usize::from(channels))
        })?;
        wav::movie_audio(dir, channels, &data, frames)
    }
}

impl Import {
    pub(super) fn movie(&self, file: File, dir: &Path, ext: &str) -> Result<Take> {
        let mut decoder = Decoder { file, ext };
        let info = decoder.probe(self)?;
        let (num, den) = info.rate;
        let rate = (f64::from(num) / f64::from(den)).round() as u32;
        let selection = self.selection(info.size, rate)?;
        let fps = selection.fps;
        let offset = (f64::from(selection.from) * f64::from(SAMPLE_RATE)).round() as u64;
        let n = decoder.frames(dir, &selection, offset)?;
        let mut source = json!({
            "size":info.size, "fps":format!("{num}/{den}"), "video_start":info.video_start
        });
        if let Some((channels, start)) = info.audio {
            let frames = (f64::from(n * SAMPLE_RATE) / f64::from(fps)).round() as usize;
            decoder.audio(dir, channels, offset, frames)?;
            source["channels"] = json!(channels);
            source["audio_start"] = json!(start);
        }
        Ok(Take {
            selection,
            length: format!("{n}f"),
            plate: Some(format!("frames frames={n} fps={fps}")),
            audio: info.audio.is_some(),
            source,
        })
    }
}
