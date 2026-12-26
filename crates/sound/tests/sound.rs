use std::path::Path;
use strike_sound::{Cue, KINDS, SAMPLE_RATE, mix, stem, validate};

fn cue(kind: &str) -> Cue {
    Cue {
        id: kind.into(),
        kind: kind.into(),
        duration: 0.19,
        seed: 418,
        ..Cue::default()
    }
}

fn layer(cue: &Cue, duration: f32) -> Vec<[f32; 2]> {
    stem(cue, duration, Path::new(".")).unwrap()
}

#[test]
fn strict_json_and_validation() {
    let c: Cue = serde_json::from_str(r#"{"kind":"metal","id":"clash"}"#).unwrap();
    assert_eq!(c.speed, 1.0);
    assert_eq!(c.duration, 1.0);
    assert_eq!(c.reverb, 0.0);
    validate(&c).unwrap();
    let json = serde_json::to_string(&c).unwrap();
    assert_eq!(serde_json::from_str::<Cue>(&json).unwrap().id, c.id);
    assert!(serde_json::from_str::<Cue>(r#"{"kind":"metal","id":"clash","pich":1}"#).is_err());
    for bad in [
        Cue::default(),
        cue("odd"),
        cue("sample"),
        Cue {
            speed: 0.0,
            ..cue("fire")
        },
        Cue {
            gain_db: f32::NAN,
            ..cue("fire")
        },
        Cue {
            pan: -1.01,
            ..cue("impact")
        },
        Cue {
            feedback: 1.0,
            ..cue("wind")
        },
        Cue {
            highpass_hz: Some(800.0),
            lowpass_hz: Some(400.0),
            ..cue("glass")
        },
        Cue {
            path: Some("x".into()),
            trim_start: 0.7,
            trim_end: Some(0.2),
            ..cue("sample")
        },
        Cue {
            trim_end: Some(2.0),
            ..cue("thunder")
        },
    ] {
        assert!(validate(&bad).is_err(), "{bad:?}");
    }
    assert!(mix(&[c.clone(), c], 0.1, Path::new(".")).is_err());
    for length in [0.0, -1.0, f32::INFINITY, f32::NAN] {
        assert!(mix(&[], length, Path::new(".")).is_err());
    }
}

#[test]
fn presets_are_stereo_seeded_and_repeatable() {
    for &kind in KINDS.iter().filter(|&&k| k != "sample") {
        let mut c = cue(kind);
        let a = layer(&c, 0.19);
        assert_eq!(a.len(), 9120);
        assert_eq!(a[0], [0.0; 2]);
        assert_eq!(a[a.len() - 1], [0.0; 2]);
        assert!(
            a.iter().flatten().all(|v| v.is_finite() && v.abs() < 1.0),
            "{kind}"
        );
        assert!(a.iter().any(|x| (x[0] - x[1]).abs() > 0.01), "{kind}");
        c.id = "different".into();
        c.start = 0.01;
        let b = layer(&c, 0.20);
        assert!(b[..480].iter().all(|x| x == &[0.0; 2]));
        assert!(b[480..] == a[..], "{kind} changed with ID or placement");
        c.seed += 1;
        assert!(layer(&c, 0.20) != b, "seed ignored by {kind}");
    }
}

#[test]
fn changing_preview_length_keeps_the_same_audio_until_the_safety_taper() {
    for &kind in KINDS.iter().filter(|&&k| k != "sample") {
        let c = Cue {
            fade_out: 0.12,
            ..cue(kind)
        };
        let full = layer(&c, 0.19);
        let cut = layer(&c, 0.09);
        assert!(full[..4200] == cut[..4200], "{kind} changed before cut");
        assert_eq!(cut.last(), Some(&[0.0; 2]));
    }
}

#[test]
fn reversed_source_preserves_timeline_position_and_speed() {
    let mut c = Cue {
        start: 0.05,
        duration: 0.4,
        speed: 2.0,
        pitch: -7.0,
        ..cue("whoosh")
    };
    let forwards = layer(&c, 0.3);
    c.reverse = true;
    let reverse = layer(&c, 0.3);
    assert!(reverse[..2400].iter().all(|x| *x == [0.0; 2]));
    assert!(reverse[12000..].iter().all(|x| *x == [0.0; 2]));
    for i in 120..9480 {
        assert_eq!(forwards[2400 + i], reverse[11999 - i]);
    }
}

#[test]
fn stems_sum_exactly_when_master_has_headroom() {
    let a = Cue {
        gain_db: -10.0,
        pan: -1.0,
        ..cue("metal")
    };
    let b = Cue {
        gain_db: -10.0,
        width: 0.0,
        start: 0.035,
        ..cue("crack")
    };
    let left = layer(&a, 0.24);
    let center = layer(&b, 0.24);
    assert!(left.iter().all(|x| x[1] == 0.0));
    assert!(center.iter().all(|x| x[0] == x[1]));
    let result = mix(&[a, b], 0.24, Path::new(".")).unwrap();
    assert_eq!(result.report.limited_frames, 0);
    assert!((0.035..0.036).contains(&result.report.cues[1].onset.unwrap()));
    for ((l, c), frame) in left.iter().zip(center).zip(result.samples) {
        assert_eq!(frame, [l[0] + c[0], l[1] + c[1]]);
    }
}

#[test]
fn silence_and_clipping_have_finite_reports() {
    let silence = mix(&[], 0.25, Path::new(".")).unwrap();
    assert_eq!(silence.samples.len(), (SAMPLE_RATE / 4) as usize);
    assert_eq!(silence.report.peak_time, None);
    assert_eq!(silence.report.peak, 0.0);
    assert!(silence.report.rms_db.is_finite());
    let c = Cue {
        start: 0.125,
        gain_db: 22.0,
        ..cue("impact")
    };
    let out = mix(&[c], 0.25, Path::new(".")).unwrap();
    assert!(out.report.cues[0].truncated);
    assert!(out.report.peak_time.unwrap() >= 0.125);
    assert!(out.report.pre_limit_clipped_frames > 0);
    assert!(out.report.limited_frames >= out.report.pre_limit_clipped_frames);
    assert_eq!(out.report.clipped_frames, 0);
    assert!((out.report.peak - 0.97).abs() < 1e-5);
    assert!(serde_json::to_string(&out.report).is_ok());
}

#[test]
fn echo_taps_and_room_tail_extend_past_the_dry_cue() {
    let mut c = Cue {
        duration: 0.025,
        echo: 0.66,
        echo_ms: 50.0,
        feedback: 0.34,
        ..cue("crack")
    };
    let echoed = layer(&c, 0.15);
    assert!(echoed[1200..2400].iter().all(|&x| x == [0.0; 2]));
    for i in [2400, 4800] {
        assert!(echoed[i..i + 1200].iter().any(|x| x[0].abs() > 0.01));
    }
    c.echo = 0.0;
    c.reverb = 0.6;
    c.decay = 0.28;
    let wet = layer(&c, 0.5);
    assert!(wet[2400..4800].iter().any(|x| x[0].abs() > 0.005));
    assert!(wet[22000..].iter().all(|x| x == &[0.0; 2]));
}

#[test]
fn extreme_settings_stay_finite() {
    for &kind in KINDS.iter().filter(|&&k| k != "sample") {
        for (pitch, speed) in [(-36.0, 0.125), (36.0, 8.0)] {
            let c = Cue {
                pitch,
                speed,
                drive: 1.0,
                ratio: 20.0,
                threshold_db: -72.0,
                bass_db: 18.0,
                mid_db: -18.0,
                mid_hz: 40.0,
                treble_db: 18.0,
                highpass_hz: Some(10.0),
                lowpass_hz: Some(22000.0),
                echo: 1.0,
                echo_ms: 5.0,
                feedback: 0.9,
                reverb: 1.0,
                decay: 8.0,
                ..cue(kind)
            };
            let output = layer(&c, 0.06);
            assert!(output.iter().flatten().all(|x| x.is_finite()), "{kind}");
        }
    }
}
