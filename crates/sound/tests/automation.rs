use std::path::Path;
use strike_sound::{Cue, Curve, KINDS, mix, stem, validate};

fn cue() -> Cue {
    Cue {
        id: "servo".into(),
        kind: "wind".into(),
        start: 0.04,
        duration: 0.4,
        speed: 2.0,
        pitch: 9.0,
        reverse: true,
        ..Cue::default()
    }
}

fn ramp(a: f32, b: f32) -> Option<Curve> {
    Some(Curve {
        keys: vec![(0.0, a), (1.0, b)],
        smooth: false,
    })
}

fn frames(c: &Cue, seconds: f32) -> Vec<[f32; 2]> {
    stem(c, seconds, Path::new(".")).unwrap()
}

#[test]
fn strict_keys_and_json_round_trip() {
    let mut c = cue();
    assert!(!serde_json::to_string(&c).unwrap().contains("_curve"));
    for invalid in [
        vec![],
        vec![(0.0, 0.0); 129],
        vec![(-0.1, 0.0)],
        vec![(1.1, 0.0)],
        vec![(0.0, 0.0), (0.0, 0.5)],
        vec![(0.8, 0.0), (0.7, 0.5)],
        vec![(f32::NAN, 0.0)],
        vec![(0.0, f32::INFINITY)],
        vec![(0.5, -1.01)],
    ] {
        c.pan_curve = Some(Curve {
            keys: invalid,
            smooth: true,
        });
        let err = validate(&c).unwrap_err();
        assert!(err.contains("servo") && err.contains("pan"));
    }
    c.pan_curve = Some(Curve {
        keys: (0..128)
            .map(|i| (i as f32 / 127.0, if i % 2 == 0 { -1.0 } else { 1.0 }))
            .collect(),
        smooth: true,
    });
    c.width_curve = ramp(0.0, 2.01);
    assert!(validate(&c).is_err());
    c.width_curve = ramp(0.0, 2.0);
    c.gain_db_curve = ramp(-96.0, 24.01);
    assert!(validate(&c).is_err());
    c.gain_db_curve = ramp(-96.0, 24.0);
    let restored: Cue = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    let a = frames(&c, 0.25);
    assert!(a.iter().flatten().all(|x| x.is_finite()));
    assert!(a == frames(&restored, 0.25));
}

#[test]
fn constants_preserve_every_scalar_sample() {
    for &kind in KINDS.iter().filter(|&&k| k != "sample") {
        for (pan, width, gain_db) in [(0.0, 1.0, 0.0), (0.67, 1.4, -8.0)] {
            let scalar = Cue {
                kind: kind.into(),
                pan,
                width,
                gain_db,
                echo: 0.2,
                echo_ms: 17.,
                ..cue()
            };
            let flat = Cue {
                pan_curve: ramp(pan, pan),
                gain_db_curve: ramp(gain_db, gain_db),
                width_curve: Some(Curve {
                    keys: vec![(0.3, width)],
                    smooth: true,
                }),
                ..scalar.clone()
            };
            assert!(frames(&scalar, 0.32) == frames(&flat, 0.32), "{kind}");
        }
    }
}

#[test]
fn movement_follows_playback_time_even_when_reversed_or_cut() {
    let c = Cue {
        pan_curve: Some(Curve {
            keys: vec![(0.25, -1.0), (0.75, 1.0)],
            smooth: true,
        }),
        gain_db_curve: ramp(-12.0, 0.0),
        width_curve: ramp(2.0, 0.0),
        ..cue()
    };
    let input = frames(&cue(), 0.25);
    let full = frames(&c, 0.25);
    let cut = frames(&c, 0.14);
    assert!(full[..6600] == cut[..6600]); // before the cut's 120-frame safety fade
    assert!(
        full[..1920]
            .iter()
            .chain(&full[11520..])
            .all(|&x| x == [0.0; 2])
    );
    let mut error = 0.0_f32;
    for i in 0..9600 {
        let t = i as f32 / 9600.0;
        let u = ((t - 0.25) * 2.0).clamp(0.0, 1.0);
        let pan = 2.0 * (3.0 - 2.0 * u) * u * u - 1.0;
        let [l, r] = input[1920 + i];
        let mid = (l + r) * 0.5;
        let side = (l - r) * (1.0 - t) * (1.0 - pan.abs()).sqrt();
        let g = 10_f32.powf((-12.0 + 12.0 * t) / 20.0);
        let expected = [
            g * (mid * (1.0 - pan).sqrt() + side),
            g * (mid * (1.0 + pan).sqrt() - side),
        ];
        for (v, w) in full[1920 + i].iter().zip(expected) {
            error = error.max((v - w).abs());
        }
    }
    assert!(error < 1e-5, "maximum error {error}");
    assert!(full[1920..4320].iter().all(|x| x[1] == 0.0));
    assert!(full[9120..11520].iter().all(|x| x[0] == 0.0));
}

#[test]
fn wet_tail_holds_final_values_and_stems_reconstruct_the_bus() {
    let fixed = Cue {
        echo: 0.56,
        echo_ms: 27.,
        feedback: 0.0,
        reverb: 0.41,
        decay: 0.15,
        pan: 0.53,
        width: 0.36,
        gain_db: -10.0,
        ..cue()
    };
    let moving = Cue {
        pan_curve: ramp(-0.9, fixed.pan),
        width_curve: ramp(2.0, fixed.width),
        gain_db_curve: ramp(-18.0, fixed.gain_db),
        ..fixed.clone()
    };
    let a = frames(&fixed, 0.6);
    let b = frames(&moving, 0.6);
    assert!(a[..11520] != b[..11520]);
    assert!(b[11520..].iter().any(|x| x[1].abs() > 0.005));
    assert!(a[11520..] == b[11520..]);
    let mix = mix(
        &[
            Cue {
                id: "fixed".into(),
                ..fixed
            },
            moving,
        ],
        0.6,
        Path::new("."),
    )
    .unwrap();
    let report = &mix.report;
    assert_eq!(report.limited_frames, 0);
    assert!(!report.cues[1].truncated);
    assert_eq!(report.cues[1].dry_end, 0.24);
    assert!((0.04..0.06).contains(&report.cues[1].onset.unwrap()));
    assert!((6.0..32.0).contains(&report.crest_db));
    for ((left, right), sample) in a.iter().zip(&b).zip(mix.samples) {
        assert_eq!(sample, [left[0] + right[0], left[1] + right[1]]);
    }
}
