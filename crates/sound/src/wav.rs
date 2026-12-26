//! Decode only the selected region, using bounded reads even for reversed WAVs.
use super::{Cue, Frame, SAMPLE_RATE};
use hound::{SampleFormat, WavReader};
use std::{f64::consts::PI, path::Path, sync::OnceLock};

const LOBES: usize = 18;
const RESOLUTION: usize = 512;

// A Blackman-windowed sinc, sampled densely enough to interpolate its kernel
// instead of doing trigonometry for every tap of every output frame.
fn kernel() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..=LOBES * RESOLUTION + 1)
            .map(|i| {
                if i == 0 {
                    return 1.0;
                }
                let x = PI * i as f64 / RESOLUTION as f64;
                let w = x / LOBES as f64;
                let window = 0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos();
                (x.sin() / x * window) as f32
            })
            .collect()
    })
}

fn interpolate(src: &[Frame], center: f64, scale: f64, radius: f64) -> Frame {
    let low = (center - radius).ceil() as usize;
    let high = ((center + radius).floor() as usize + 1).min(src.len());
    let table = kernel();
    let mut sum = [0.0; 2];
    let mut norm = 0.0;
    for (i, sample) in src[low..high].iter().enumerate() {
        let p = ((low + i) as f64 - center).abs() * scale * RESOLUTION as f64;
        let index = (p as usize).min(LOBES * RESOLUTION);
        let weight = table[index] + (table[index + 1] - table[index]) * (p.fract() as f32);
        sum[0] += sample[0] * weight;
        sum[1] += sample[1] * weight;
        norm += weight;
    }
    [sum[0] / norm, sum[1] / norm]
}

fn decode(
    it: impl Iterator<Item = hound::Result<f32>>,
    stereo: bool,
    count: usize,
    out: &mut Vec<Frame>,
) -> Result<(), String> {
    let mut iter = it;
    let mut sample = || {
        let x = iter
            .next()
            .ok_or("unexpected end of WAV data")?
            .map_err(|e| e.to_string())?;
        if !x.is_finite() || x.abs() > 1.0e6 {
            return Err("invalid floating-point WAV amplitude".to_string());
        }
        Ok(x)
    };
    out.clear();
    for _ in 0..count {
        let l = sample()?;
        let r = if stereo { sample()? } else { l };
        out.push([l, r]);
    }
    Ok(())
}

pub(super) fn read(
    path: &Path,
    cue: &Cue,
    pitch: f32,
    available: usize,
) -> Result<(Vec<Frame>, usize), String> {
    let mut reader = WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    if !(1..=2).contains(&spec.channels) {
        return Err("expected a mono or stereo WAV".into());
    }
    if !(1..=384000).contains(&spec.sample_rate) {
        return Err(format!(
            "unsupported WAV sample rate {} Hz",
            spec.sample_rate
        ));
    }
    if !matches!(
        (spec.sample_format, spec.bits_per_sample),
        (SampleFormat::Int, 8 | 16 | 24 | 32) | (SampleFormat::Float, 32)
    ) {
        return Err("expected 8/16/24/32-bit PCM or 32-bit float WAV".into());
    }
    let rate = f64::from(spec.sample_rate);
    let to_frame = |sec: f32| (f64::from(sec) * rate).round() as u32;
    let start = to_frame(cue.trim_start);
    let end = reader
        .duration()
        .min(cue.trim_end.map_or(u32::MAX, to_frame))
        .min(start.saturating_add(to_frame(cue.duration)));
    if start >= end {
        return Err("WAV selection is empty or starts past the end of the file".into());
    }
    let selection = (end - start) as usize;
    let step = f64::from(cue.speed) * f64::from(pitch) * rate / f64::from(SAMPLE_RATE);
    let length = ((selection as f64 / step).round() as usize).max(1);
    let mut audio = vec![[0.0; 2]; available.min(length)];

    // At high rates widen the low-pass kernel to reject content above the new Nyquist.
    let scale = 0.95 / step.max(1.0);
    let direct = step == 1.0;
    let radius = if direct { 0.0 } else { LOBES as f64 / scale };
    let index = |i: usize| if cue.reverse { length - 1 - i } else { i };
    let position = |i: usize| (index(i) as f64 + 0.5) * step - 0.5;
    let block = (16384.0 / step.max(1.0)) as usize;
    let mut src = Vec::new();
    for (chunk, frames) in audio.chunks_mut(block).enumerate() {
        let first = chunk * block;
        let a = position(first);
        let b = position(first + frames.len() - 1);
        let low = (a.min(b) - radius).floor() as usize;
        let high = ((a.max(b) + radius).ceil() as usize + 1).min(selection);
        reader.seek(start + low as u32).map_err(|e| e.to_string())?;
        let stereo = spec.channels == 2;
        match spec.sample_format {
            SampleFormat::Float => decode(reader.samples::<f32>(), stereo, high - low, &mut src)?,
            SampleFormat::Int => {
                let unit = 2.0f32.powi(1 - i32::from(spec.bits_per_sample));
                let samples = reader.samples::<i32>().map(|s| s.map(|v| v as f32 * unit));
                decode(samples, stereo, high - low, &mut src)?;
            }
        }
        for (i, frame) in frames.iter_mut().enumerate() {
            *frame = if direct {
                src[index(first + i) - low]
            } else {
                interpolate(&src, position(first + i) - low as f64, scale, radius)
            };
        }
    }
    Ok((audio, length))
}
