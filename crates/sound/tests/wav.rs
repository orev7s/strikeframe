use hound::{SampleFormat, WavSpec, WavWriter};
use std::{
    f32::consts::TAU,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};
use strike_sound::{Cue, mix, stem};

struct Fixture {
    base: PathBuf,
    cue: Cue,
}

impl Fixture {
    fn write<T: hound::Sample>(spec: WavSpec, samples: impl IntoIterator<Item = T>) -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::temp_dir();
        let path = format!(
            "strike-fixture-{}-{}.wav",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        );
        let mut writer = WavWriter::create(base.join(&path), spec).unwrap();
        for value in samples {
            writer.write_sample(value).unwrap();
        }
        writer.finalize().unwrap();
        Self {
            base,
            cue: Cue {
                id: "wave".into(),
                kind: "sample".into(),
                path: Some(path),
                ..Cue::default()
            },
        }
    }

    fn float(channels: u16, rate: u32, samples: impl IntoIterator<Item = f32>) -> Self {
        Self::write(
            WavSpec {
                channels,
                sample_rate: rate,
                bits_per_sample: 32,
                sample_format: SampleFormat::Float,
            },
            samples,
        )
    }

    fn read(&self, duration: f32) -> Vec<[f32; 2]> {
        stem(&self.cue, duration, &self.base).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.base.join(self.cue.path.as_ref().unwrap()));
    }
}

fn rms(signal: &[[f32; 2]], channel: usize) -> f32 {
    (signal.iter().map(|x| x[channel] * x[channel]).sum::<f32>() / signal.len() as f32).sqrt()
}

#[test]
fn mono_pcm_widths_are_scaled_and_copied_to_both_channels() {
    for bits in [8, 16, 24, 32] {
        let input = Fixture::write(
            WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: bits,
                sample_format: SampleFormat::Int,
            },
            vec![-(1i32 << (bits - 2)); 1000],
        );
        let data = input.read(0.05);
        assert_eq!(data[0], [0.0; 2]);
        assert_eq!(data[450], [-0.5; 2]);
        assert_eq!(data[999], [0.0; 2]);
        assert_eq!(data[1000], [0.0; 2]);
    }
}

#[test]
fn stereo_trim_reverses_the_selected_region_even_across_read_blocks() {
    let mut input = Fixture::float(
        2,
        48000,
        (0..48000).flat_map(|i| {
            let x = i as f32 / 48000.0;
            [x, -x * 0.5]
        }),
    );
    input.cue.start = 0.01;
    input.cue.trim_start = 0.125;
    input.cue.trim_end = Some(0.875);
    input.cue.duration = 0.8;
    input.cue.reverse = true;
    let data = input.read(0.8);
    for i in [160, 16383, 16384, 26000, 33000, 35700] {
        let x = (41999 - i) as f32 / 48000.0;
        assert_eq!(data[i + 480], [x, -0.5 * x]);
    }
    assert!(data[36480..].iter().all(|x| *x == [0.0; 2]));
    let cut = input.read(0.2);
    assert!(cut[..9480] == data[..9480]);
    input.cue.duration = 0.125;
    let data = input.read(0.5);
    assert_eq!(data[480 + 200][0], 11799.0 / 48000.0);
    assert_eq!(data[6480], [0.0; 2]);
}

#[test]
fn arbitrary_rate_conversion_and_pitch_are_phase_continuous() {
    let mut wav = Fixture::float(
        1,
        44100,
        (0..22050).map(|i| (i as f32 * TAU / 147.0).sin() * 0.4),
    );
    wav.cue.pitch = 12.0;
    wav.cue.speed = 0.75;
    let out = mix(&[wav.cue.clone()], 0.4, &wav.base).unwrap();
    assert!((out.report.cues[0].dry_end - 1.0 / 3.0).abs() < 1e-6);
    let step = 44100.0 * 1.5 / 48000.0;
    for (i, frame) in out.samples.iter().enumerate().take(15800).skip(200) {
        let expected = (((i as f32 + 0.5) * step - 0.5) * TAU / 147.0).sin() * 0.4;
        assert!((frame[0] - expected).abs() < 0.0002, "frame {i}");
    }
    wav.cue.reverse = true;
    let reversed = wav.read(0.4);
    for (i, x) in reversed.iter().enumerate().take(15800).skip(200) {
        assert!((out.samples[15999 - i][0] - x[0]).abs() < 1e-6, "frame {i}");
    }
}

#[test]
fn fast_playback_removes_out_of_band_energy() {
    let mut wav = Fixture::float(
        2,
        48000,
        (0..12000).flat_map(|i| {
            let t = i as f32 / 48000.0;
            [(TAU * 1000.0 * t).sin(), (TAU * 18000.0 * t).sin()]
        }),
    );
    wav.cue.speed = 2.0;
    let data = wav.read(0.2);
    assert!(rms(&data[200..5800], 0) > 0.69);
    assert!(rms(&data[200..5800], 1) < 0.001);
}

#[test]
fn filter_gain_and_compressor_respect_stereo_linkage() {
    let mut wav = Fixture::float(
        2,
        48000,
        (0..9600).flat_map(|i| {
            let t = i as f32 / 48000.0;
            [
                0.5 * (TAU * 50.0 * t).sin(),
                0.5 * (TAU * 10800.0 * t).sin(),
            ]
        }),
    );
    wav.cue.highpass_hz = Some(500.0);
    let high = wav.read(0.2);
    assert!(rms(&high[2400..8400], 1) > 0.33);
    assert!(rms(&high[2400..8400], 0) < 0.005);
    wav.cue.highpass_hz = None;
    wav.cue.bass_db = 6.0;
    wav.cue.treble_db = -6.0;
    wav.cue.gain_db = -6.0;
    let eq = wav.read(0.2);
    assert!(rms(&eq[2400..8400], 0) > 0.33);
    assert!(rms(&eq[2400..8400], 1) < 0.11);
    wav.cue.ratio = 6.0;
    wav.cue.threshold_db = -24.0;
    let compressed = wav.read(0.2);
    assert!(rms(&compressed[2400..8400], 0) < 0.08);
    for (a, b) in eq.iter().zip(compressed) {
        assert!((a[0] * b[1] - a[1] * b[0]).abs() < 1e-6);
    }
}

#[test]
fn invalid_data_and_empty_selections_return_errors_with_context() {
    let mut wav = Fixture::float(1, 48000, [f32::NAN]);
    let error = stem(&wav.cue, 0.01, &wav.base).unwrap_err();
    assert!(error.contains("wave") && error.contains(".wav"));
    wav.cue.trim_start = 0.5;
    assert!(
        stem(&wav.cue, 0.01, &wav.base)
            .unwrap_err()
            .contains("empty")
    );
    let multichannel = Fixture::float(3, 48000, [0.25; 300]);
    assert!(stem(&multichannel.cue, 0.01, &multichannel.base).is_err());
}

#[test]
fn sample_automation_uses_trimmed_resampled_clock_and_keeps_reverse_selection() {
    use strike_sound::Curve;
    // 300 ms at 44.1 kHz, played 1.5x as fast, yields exactly 9600 stereo frames.
    let mut wav = Fixture::float(
        2,
        44100,
        (0..22050).flat_map(|i| {
            let x = i as f32 / 44100.0;
            if (4410..17640).contains(&i) {
                [x * 1.5, x * 0.5]
            } else {
                [-1.0, -1.0]
            }
        }),
    );
    wav.cue.start = 0.01;
    wav.cue.trim_start = 0.1;
    wav.cue.trim_end = Some(0.4);
    wav.cue.duration = 0.5;
    wav.cue.speed = 0.75;
    wav.cue.pitch = 12.0;
    wav.cue.reverse = true;
    let raw = wav.read(0.25);
    let ramp = |a, b| {
        Some(Curve {
            keys: vec![(0.0, a), (1.0, b)],
            smooth: false,
        })
    };
    wav.cue.gain_db_curve = ramp(0., 0.);
    wav.cue.pan_curve = ramp(0., 0.);
    wav.cue.width_curve = ramp(1., 1.);
    assert!(raw == wav.read(0.25));
    wav.cue.pan_curve = ramp(-1., 1.);
    wav.cue.width_curve = ramp(0., 2.);
    wav.cue.gain_db_curve = ramp(-12., 0.);
    let out = mix(&[wav.cue.clone()], 0.25, &wav.base).unwrap();
    assert_eq!(out.report.cues[0].dry_end, 0.21);
    assert!(
        out.samples[..480]
            .iter()
            .chain(&out.samples[10080..])
            .all(|&v| v == [0.; 2])
    );
    assert!(out.samples[..4680] == wav.read(0.1)[..4680]);
    for i in [160, 1200, 2400, 4800, 7200, 8400, 9400] {
        let t = i as f32 / 9600.;
        let x = 0.4 - (i as f32 + 0.5) * 1.5 / 48000. - 0.5 / 44100.;
        let l = (2. - 2. * t).sqrt();
        let r = (2. * t).sqrt();
        let g = 10_f32.powf((-12. + 12. * t) / 20.);
        let side = x * t * l.min(r);
        let [a, b] = out.samples[480 + i];
        assert!((a - g * (x * l + side)).abs() < 1e-5, "left {i}");
        assert!((b - g * (x * r - side)).abs() < 1e-5, "right {i}");
    }
}
