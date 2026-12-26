use super::{Import, Take, decoder::error};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use serde_json::json;
use std::{fs::File, io::BufReader, path::Path};
use strike_sound::SAMPLE_RATE;
use strikeframe::scene::Result;

fn valid(sample: f32) -> Result<f32> {
    if !sample.is_finite() || sample.abs() > 1.0e6 {
        return Err("invalid floating-point audio amplitude".into());
    }
    Ok(sample)
}

impl Import {
    pub(super) fn wav(&self, input: File, dir: &Path) -> Result<Take> {
        if self.no_audio {
            return Err("omit --no-audio when importing a WAV".into());
        }
        let selection = self.selection((900, 600), 60)?;
        let bytes = input.metadata().map_err(error)?.len();
        let mut wav = WavReader::new(BufReader::new(input)).map_err(error)?;
        let spec = wav.spec();
        if !(1..=2).contains(&spec.channels)
            || !(1..=384000).contains(&spec.sample_rate)
            || !matches!(
                (spec.sample_format, spec.bits_per_sample),
                (SampleFormat::Int, 8 | 16 | 24 | 32) | (SampleFormat::Float, 32)
            )
        {
            return Err("use a mono or stereo PCM or float WAV up to 384 kHz".into());
        }
        if u64::from(wav.len()) * u64::from(spec.bits_per_sample / 8) > bytes {
            return Err("WAV declares more sample data than the file contains".into());
        }
        let rate = f64::from(spec.sample_rate);
        let position = |s: f32| (f64::from(s) * rate).round() as u32;
        let start = position(selection.from);
        let left = wav.duration().saturating_sub(start);
        let frames = selection.dur.map(position).unwrap_or(left);
        if frames == 0 || frames > left {
            return Err("WAV selection is empty or past the end. Reduce --from or --dur".into());
        }
        let length = (f64::from(frames) / rate) as f32;
        if !(0.01..=60.).contains(&length) {
            return Err("select 10ms to 60s of the WAV with --from and --dur".into());
        }
        wav.seek(start).map_err(error)?;
        let mut out = WavWriter::create(dir.join("audio.wav"), spec).map_err(error)?;
        let n = (frames * u32::from(spec.channels)) as usize;
        match spec.sample_format {
            SampleFormat::Float => {
                for s in wav.samples::<f32>().take(n) {
                    out.write_sample(valid(s.map_err(error)?)?).map_err(error)?;
                }
            }
            SampleFormat::Int => {
                for s in wav.samples::<i32>().take(n) {
                    out.write_sample(s.map_err(error)?).map_err(error)?;
                }
            }
        }
        if out.len() as usize != n {
            return Err("incomplete WAV selection".into());
        }
        out.finalize().map_err(error)?;
        Ok(Take {
            selection,
            length: format!("{length}s"),
            plate: None,
            audio: true,
            source: json!({"rate":spec.sample_rate, "channels":spec.channels}),
        })
    }
}

// Keep float peaks and mono/stereo layout intact. If the stream ends early,
// the remainder of the picture clock is silence.
pub(super) fn movie_audio(dir: &Path, channels: u16, data: &[u8], frames: usize) -> Result<()> {
    let spec = WavSpec {
        channels,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };
    if !data.len().is_multiple_of(4 * usize::from(channels)) {
        return Err("incomplete audio sample from FFmpeg".into());
    }
    let mut out = WavWriter::create(dir.join("audio.wav"), spec).map_err(error)?;
    let mut samples = data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b));
    for _ in 0..frames * usize::from(channels) {
        out.write_sample(valid(samples.next().unwrap_or(0.))?)
            .map_err(error)?;
    }
    out.finalize().map_err(error)
}
