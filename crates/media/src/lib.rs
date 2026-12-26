//! Streaming media output for Strikeframe. All RGBA input is straight
//! (unassociated), tightly packed, in top-to-bottom scanline order.
#![forbid(unsafe_code)]

mod avi;
mod ffmpeg;
mod palette;
mod pcm;

use std::{
    fmt::Display,
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempPath};

fn describe(err: impl Display) -> String {
    err.to_string()
}

// The encoder always closes before the path is moved or removed, including
// on Windows. The destination is only touched by the final rename.
struct Output {
    temp: TempPath,
    dest: PathBuf,
}

impl Output {
    fn create(path: &Path) -> Result<(Self, File), String> {
        let dest = std::path::absolute(path).map_err(describe)?;
        if path.file_name().is_none() || dest.is_dir() {
            return Err(format!("expected an output file at {}", path.display()));
        }
        let parent = dest.parent().ok_or("output path has no parent")?;
        let (file, temp) = NamedTempFile::new_in(parent)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?
            .into_parts();
        Ok((Self { temp, dest }, file))
    }

    fn publish(self) -> Result<(), String> {
        if self.temp.metadata().map_err(describe)?.len() == 0 {
            return Err("encoder returned an empty file".into());
        }
        self.temp
            .persist(&self.dest)
            .map_err(|e| format!("cannot publish {}: {e}", self.dest.display()))
    }
}

fn frame_bytes(w: u32, h: u32) -> Result<usize, String> {
    if w == 0 || h == 0 || w.max(h) > i32::MAX as u32 {
        return Err(format!("invalid frame dimensions {w}x{h}"));
    }
    (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4))
        .filter(|n| *n <= isize::MAX as usize)
        .ok_or_else(|| format!("frame dimensions too large: {w}x{h}"))
}

fn check_rgba(w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let expected = frame_bytes(w, h)?;
    if rgba.len() != expected {
        return Err(format!(
            "expected {expected} RGBA bytes for {w}x{h}, got {}",
            rgba.len()
        ));
    }
    Ok(())
}

// Composite straight RGBA over black for formats without an alpha channel.
fn matte(rgb: &mut Vec<u8>, rgba: &[u8]) {
    rgb.clear();
    rgb.reserve(rgba.len() / 4 * 3);
    for pixel in rgba.as_chunks::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for &c in &pixel[..3] {
            rgb.push(((u16::from(c) * alpha + 127) / 255) as u8);
        }
    }
}

fn image<W: Write>(file: W, w: u32, h: u32) -> png::Encoder<'static, W> {
    let mut encoder = png::Encoder::new(file, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder
}

fn encode_png(file: impl Write, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let mut writer = image(file, w, h).write_header().map_err(describe)?;
    writer.write_image_data(rgba).map_err(describe)?;
    writer.finish().map_err(describe)
}

/// Encode and flush a lossless 8-bit RGBA PNG to a caller-managed writer.
pub fn write_png(file: impl Write, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    check_rgba(w, h, rgba)?;
    encode_png(file, w, h, rgba)
}

/// Write a lossless 8-bit RGBA PNG.
pub fn png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    check_rgba(w, h, rgba)?;
    let (output, file) = Output::create(path)?;
    encode_png(file, w, h, rgba)?;
    output.publish()
}

/// Write 48 kHz stereo 24-bit PCM. Each pair is one [left, right] sample,
/// with amplitudes clipped to the range -1.0 to 1.0.
pub fn wav(path: &Path, samples: &[[f32; 2]]) -> Result<(), String> {
    let (output, file) = Output::create(path)?;
    pcm::wave(file, samples).map_err(describe)?;
    output.publish()
}

#[derive(Clone, Copy)]
struct Spec {
    w: u32,
    h: u32,
    fps: u32,
    frames: u32,
}

impl Spec {
    fn samples(self) -> u64 {
        pcm::boundary(self.frames, pcm::RATE, self.fps)
    }
}

enum Encoder {
    Avi(Box<avi::Avi>),
    Gif(gif::Encoder<BufWriter<File>>),
    Apng(Box<png::Writer<File>>),
    External(ffmpeg::Ffmpeg),
}

/// One movie in progress. Dropping it before [finish](Movie::finish) cancels
/// the write and leaves any existing destination intact.
pub struct Movie {
    spec: Spec,
    written: u32,
    active: Option<(Encoder, Output)>,
}

impl Movie {
    /// Select a writer by extension. AVI, MP4, WebM and MOV encode nonempty
    /// stereo 48 kHz audio, trimming or padding to the nearest sample.
    pub fn new(
        path: &Path,
        w: u32,
        h: u32,
        fps: u32,
        frames: u32,
        audio: &[[f32; 2]],
    ) -> Result<Movie, String> {
        frame_bytes(w, h)?;
        if frames == 0 || fps == 0 {
            return Err("frame count and frame rate must be positive".into());
        }
        let spec = Spec { w, h, fps, frames };
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let (output, file) = Output::create(path)?;
        let encoder = match ext.as_str() {
            "avi" => Encoder::Avi(Box::new(
                avi::Avi::new(file, spec, audio).map_err(describe)?,
            )),
            "gif" => {
                if fps > 100 {
                    return Err("GIF supports at most 100 fps due to centisecond timing".into());
                }
                let width = u16::try_from(w).map_err(|_| "GIF width exceeds 65535")?;
                let height = u16::try_from(h).map_err(|_| "GIF height exceeds 65535")?;
                let mut enc = gif::Encoder::new(BufWriter::new(file), width, height, &[])
                    .map_err(describe)?;
                enc.set_repeat(gif::Repeat::Infinite).map_err(describe)?;
                Encoder::Gif(enc)
            }
            "apng" => {
                let rate = u16::try_from(fps).map_err(|_| "APNG rate exceeds 65535 fps")?;
                let mut enc = image(file, w, h);
                enc.set_animated(frames, 0).map_err(describe)?;
                enc.set_frame_delay(1, rate).map_err(describe)?;
                enc.set_blend_op(png::BlendOp::Source).map_err(describe)?;
                Encoder::Apng(Box::new(enc.write_header().map_err(describe)?))
            }
            "mp4" | "webm" | "mov" => {
                drop(file);
                Encoder::External(ffmpeg::Ffmpeg::new(&output.temp, &ext, spec, audio)?)
            }
            _ => {
                return Err(format!(
                    "unsupported movie extension '.{ext}' (expected avi, gif, apng, mp4, webm or mov)"
                ));
            }
        };
        Ok(Movie {
            spec,
            written: 0,
            active: Some((encoder, output)),
        })
    }

    /// Encode one complete frame. Any failure aborts the movie.
    pub fn push(&mut self, rgba: &[u8]) -> Result<(), String> {
        let mut pending = self.active.take().ok_or("movie was aborted")?;
        let Spec { w, h, fps, frames } = self.spec;
        if self.written == frames {
            return Err(format!("movie already has all {frames} frames"));
        }
        check_rgba(w, h, rgba)?;
        match &mut pending.0 {
            Encoder::Avi(avi) => avi.push(self.written, rgba).map_err(describe)?,
            Encoder::Apng(writer) => writer.write_image_data(rgba).map_err(describe)?,
            Encoder::Gif(writer) => {
                let mut frame = palette::frame(w, h, rgba);
                let tick = |n| pcm::boundary(n, 100, fps);
                frame.delay = (tick(self.written + 1) - tick(self.written)) as u16;
                writer.write_frame(&frame).map_err(describe)?;
            }
            Encoder::External(ff) => ff.push(rgba)?,
        }
        self.written += 1;
        self.active = Some(pending);
        Ok(())
    }

    /// Finalize metadata and publish the completed file atomically.
    pub fn finish(self) -> Result<(), String> {
        let pending = self.active.ok_or("movie was aborted")?;
        if self.written != self.spec.frames {
            return Err(format!(
                "expected {} frames, got {}",
                self.spec.frames, self.written
            ));
        }
        let (enc, output) = pending;
        match enc {
            Encoder::Avi(avi) => avi.finish().map_err(describe)?,
            Encoder::Gif(writer) => writer
                .into_inner()
                .map_err(describe)?
                .flush()
                .map_err(describe)?,
            Encoder::Apng(writer) => writer.finish().map_err(describe)?,
            Encoder::External(ff) => ff.finish()?,
        }
        output.publish()
    }
}
