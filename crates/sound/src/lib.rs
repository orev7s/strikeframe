#![doc = include_str!("../README.md")]

mod dsp;
mod synth;
mod wav;

use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path};

pub const SAMPLE_RATE: u32 = 48_000;
pub const KINDS: &[&str] = &[
    "whoosh", "impact", "crack", "metal", "debris", "rumble", "thunder", "charge", "zap", "fire",
    "wind", "glass", "sample",
];
const RATE: f32 = SAMPLE_RATE as f32;
const MAX_SECONDS: f32 = 600.0;
type Frame = [f32; 2];

/// Normalized playback time and absolute control value, in increasing time order.
/// Outside the keyed interval the nearest endpoint is held.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Curve {
    pub keys: Vec<(f32, f32)>,
    #[serde(default)]
    pub smooth: bool,
}

/// One timed source and its processing chain. Times are in seconds except echo_ms.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cue {
    pub id: String,
    pub kind: String,
    pub start: f32,
    pub duration: f32,
    pub seed: u64,
    pub path: Option<String>,
    pub trim_start: f32,
    pub trim_end: Option<f32>,
    pub speed: f32,
    pub pitch: f32,
    pub reverse: bool,
    pub gain_db: f32,
    pub pan: f32,
    pub width: f32,
    /// Each supplied curve replaces its scalar for the whole cue, including tails.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain_db_curve: Option<Curve>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pan_curve: Option<Curve>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_curve: Option<Curve>,
    pub fade_in: f32,
    pub fade_out: f32,
    pub highpass_hz: Option<f32>,
    pub lowpass_hz: Option<f32>,
    pub bass_db: f32,
    pub mid_db: f32,
    pub mid_hz: f32,
    pub treble_db: f32,
    pub drive: f32,
    pub threshold_db: f32,
    pub ratio: f32,
    pub echo: f32,
    pub echo_ms: f32,
    pub feedback: f32,
    pub reverb: f32,
    pub decay: f32,
}

impl Default for Cue {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: String::new(),
            start: 0.0,
            duration: 1.0,
            seed: 0,
            path: None,
            trim_start: 0.0,
            trim_end: None,
            speed: 1.0,
            pitch: 0.0,
            reverse: false,
            gain_db: 0.0,
            pan: 0.0,
            width: 1.0,
            gain_db_curve: None,
            pan_curve: None,
            width_curve: None,
            fade_in: 0.0,
            fade_out: 0.0,
            highpass_hz: None,
            lowpass_hz: None,
            bass_db: 0.0,
            mid_db: 0.0,
            mid_hz: 1200.0,
            treble_db: 0.0,
            drive: 0.0,
            threshold_db: -18.0,
            ratio: 1.0,
            echo: 0.0,
            echo_ms: 180.0,
            feedback: 0.32,
            reverb: 0.0,
            decay: 1.4,
        }
    }
}

/// Check a single cue's parameters without opening a sample file.
pub fn validate(cue: &Cue) -> Result<(), String> {
    let id = cue.id.as_str();
    if id.trim().is_empty() {
        return Err("sound cue needs a non-empty id".into());
    }
    if !KINDS.contains(&cue.kind.as_str()) {
        return Err(format!(
            "cue {id}: unknown kind {:?}, expected one of {}",
            cue.kind,
            KINDS.join(", ")
        ));
    }
    let check = |key: &str, value: f32, min: f32, max: f32| {
        if (min..=max).contains(&value) {
            Ok(())
        } else {
            Err(format!(
                "cue {id}: {key} must be in {min}..={max}, got {value}"
            ))
        }
    };
    check("start", cue.start, 0.0, MAX_SECONDS)?;
    check("duration", cue.duration, 1.0 / RATE, MAX_SECONDS)?;
    check("speed", cue.speed, 0.125, 8.0)?;
    check("pitch", cue.pitch, -36.0, 36.0)?;
    if cue.kind == "sample" {
        if cue.path.as_ref().is_none_or(|s| s.trim().is_empty()) {
            return Err(format!("cue {id}: sample requires a path to a WAV file"));
        }
        check("trim_start", cue.trim_start, 0.0, f32::MAX)?;
        if let Some(end) = cue.trim_end
            && (!end.is_finite() || end <= cue.trim_start)
        {
            return Err(format!(
                "cue {id}: trim_end must be finite and greater than trim_start"
            ));
        }
    } else if cue.path.is_some() || cue.trim_start != 0.0 || cue.trim_end.is_some() {
        return Err(format!(
            "cue {id}: only sample accepts path, trim_start or trim_end"
        ));
    } else if cue.reverse && cue.duration / cue.speed > MAX_SECONDS {
        return Err(format!(
            "cue {id}: reversed synth exceeds {MAX_SECONDS} seconds"
        ));
    }
    for (name, base, curve, lo, hi) in [
        ("gain_db", cue.gain_db, &cue.gain_db_curve, -96.0, 24.0),
        ("pan", cue.pan, &cue.pan_curve, -1.0, 1.0),
        ("width", cue.width, &cue.width_curve, 0.0, 2.0),
    ] {
        check(name, base, lo, hi)?;
        if let Some(curve) = curve {
            if !(1..=128).contains(&curve.keys.len()) {
                return Err(format!("cue {id}: {name} needs 1..128 keys"));
            }
            let mut prev = -1.0;
            for &(time, value) in &curve.keys {
                if !(0.0..=1.0).contains(&time) || time <= prev {
                    return Err(format!(
                        "cue {id}: {name} needs increasing key times in 0..1"
                    ));
                }
                check(name, value, lo, hi)?;
                prev = time;
            }
        }
    }
    check("fade_in", cue.fade_in, 0.0, MAX_SECONDS)?;
    check("fade_out", cue.fade_out, 0.0, MAX_SECONDS)?;
    if let Some(hz) = cue.highpass_hz {
        check("highpass_hz", hz, 10.0, 22000.0)?;
    }
    if let Some(hz) = cue.lowpass_hz {
        check("lowpass_hz", hz, 10.0, 22000.0)?;
    }
    if let (Some(hp), Some(lp)) = (cue.highpass_hz, cue.lowpass_hz)
        && hp >= lp
    {
        return Err(format!("cue {id}: highpass_hz must be below lowpass_hz"));
    }
    check("bass_db", cue.bass_db, -18.0, 18.0)?;
    check("mid_db", cue.mid_db, -18.0, 18.0)?;
    check("mid_hz", cue.mid_hz, 40.0, 16000.0)?;
    check("treble_db", cue.treble_db, -18.0, 18.0)?;
    check("drive", cue.drive, 0.0, 1.0)?;
    check("threshold_db", cue.threshold_db, -72.0, 0.0)?;
    check("ratio", cue.ratio, 1.0, 20.0)?;
    check("echo", cue.echo, 0.0, 1.0)?;
    check("echo_ms", cue.echo_ms, 5.0, 2000.0)?;
    check("feedback", cue.feedback, 0.0, 0.9)?;
    check("reverb", cue.reverb, 0.0, 1.0)?;
    check("decay", cue.decay, 0.1, 8.0)
}

#[derive(Debug)]
pub struct Mix {
    pub samples: Vec<[f32; 2]>,
    pub report: MixReport,
}

/// Levels are linear unless marked dB. Times are absolute, in seconds.
#[derive(Debug, Clone, Serialize)]
pub struct MixReport {
    pub frames: usize,
    pub peak: f32,
    pub rms: f32,
    pub peak_db: f32,
    pub rms_db: f32,
    pub crest_db: f32,
    pub peak_time: Option<f32>,
    pub pre_limit_peak: f32,
    pub pre_limit_clipped_frames: usize,
    pub limited_frames: usize,
    pub clipped_frames: usize,
    pub cues: Vec<CueReport>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CueReport {
    pub id: String,
    pub start: f32,
    pub onset: Option<f32>,
    pub peak_time: Option<f32>,
    pub peak: f32,
    pub dry_end: f32,
    pub truncated: bool,
}

fn frames(seconds: f32) -> usize {
    (seconds * RATE).round() as usize
}

fn timeline(duration: f32) -> Result<usize, String> {
    if !(1.0 / RATE..=MAX_SECONDS).contains(&duration) {
        return Err(format!(
            "timeline must be between one frame and {MAX_SECONDS} seconds"
        ));
    }
    Ok(frames(duration))
}

fn level([l, r]: Frame) -> f32 {
    l.abs().max(r.abs())
}

fn peak(audio: &[Frame], offset: usize) -> (f32, Option<f32>) {
    let mut high = 0.0;
    let mut time = None;
    for (i, &frame) in audio.iter().enumerate() {
        let amplitude = level(frame);
        if amplitude > high {
            high = amplitude;
            time = Some((offset + i) as f32 / RATE);
        }
    }
    (high, time)
}

fn render(cue: &Cue, out: &mut [Frame], base: &Path) -> Result<CueReport, String> {
    let start = frames(cue.start);
    let available = out.len().saturating_sub(start);
    let pitch = (cue.pitch / 12.0).exp2();
    let (mut audio, dry_len) = if cue.kind == "sample" {
        let path = base.join(cue.path.as_deref().unwrap());
        wav::read(&path, cue, pitch, available)
            .map_err(|error| format!("cue {} ({}): {error}", cue.id, path.display()))?
    } else {
        let length = frames(cue.duration / cue.speed).max(1);
        let count = if cue.reverse && available > 0 {
            length
        } else {
            length.min(available)
        };
        let mut dry = synth::generate(cue, pitch, count, length);
        if cue.reverse {
            dry.reverse();
            dry.truncate(available);
        }
        (dry, length)
    };
    let truncated = dsp::process(&mut audio, cue, available, dry_len) || dry_len > available;
    let (peak, peak_time) = peak(&audio, start);
    let onset = audio
        .iter()
        .position(|&f| level(f) > peak * 0.01)
        .map(|i| (i + start) as f32 / RATE);
    for (dst, [left, right]) in out.iter_mut().skip(start).zip(audio) {
        dst[0] += left;
        dst[1] += right;
    }
    Ok(CueReport {
        id: cue.id.clone(),
        start: cue.start,
        onset,
        peak,
        peak_time,
        dry_end: (dry_len + start) as f32 / RATE,
        truncated,
    })
}

/// Render one post-effects layer on the project clock, before master limiting.
pub fn stem(cue: &Cue, duration: f32, base: &Path) -> Result<Vec<[f32; 2]>, String> {
    validate(cue)?;
    let mut out = vec![[0.0; 2]; timeline(duration)?];
    render(cue, &mut out, base)?;
    Ok(out)
}

/// Sum post-effects layers, apply linked look-ahead limiting, and measure levels.
pub fn mix(cues: &[Cue], duration: f32, base: &Path) -> Result<Mix, String> {
    let mut ids = HashSet::new();
    for cue in cues {
        validate(cue)?;
        if !ids.insert(&cue.id) {
            return Err(format!("duplicate sound cue id {:?}", cue.id));
        }
    }
    let mut samples = vec![[0.0; 2]; timeline(duration)?];
    let mut layers = Vec::with_capacity(cues.len());
    for cue in cues {
        layers.push(render(cue, &mut samples, base)?);
    }

    let pre_limit_peak = peak(&samples, 0).0;
    let pre_limit_clipped_frames = samples.iter().filter(|&&f| level(f) > 1.0).count();
    let limited_frames = dsp::limit(&mut samples, pre_limit_peak);
    let (peak, peak_time) = peak(&samples, 0);
    let energy: f64 = samples
        .iter()
        .flatten()
        .map(|&v| f64::from(v).powi(2))
        .sum();
    let rms = (energy / (2 * samples.len()) as f64).sqrt() as f32;
    let db = |x: f32| x.max(1.0e-8).log10() * 20.0;
    let report = MixReport {
        frames: samples.len(),
        peak,
        rms,
        peak_db: db(peak),
        rms_db: db(rms),
        crest_db: db(peak) - db(rms),
        peak_time,
        pre_limit_peak,
        pre_limit_clipped_frames,
        limited_frames,
        clipped_frames: samples.iter().filter(|&&f| level(f) > 1.0).count(),
        cues: layers,
    };
    Ok(Mix { samples, report })
}
