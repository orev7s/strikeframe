use strike_flow::{Config, Flow, Mode};

const MODES: [Mode; 3] = [Mode::Smoke, Mode::Fire, Mode::Ink];

fn settings(mode: Mode) -> Config {
    Config {
        mode,
        seed: 2384,
        resolution: 48,
        wind: 0.0,
        turbulence: 1.0,
        duration: 1.0,
    }
}

#[test]
fn shuffled_frames_match_sequential_playback() {
    let times = [0.001, 0.1249, 0.125, 0.26, 0.375, 0.45, 0.688, 0.75, 0.938];
    for mode in MODES {
        let cfg = settings(mode);
        let mut linear = Flow::new(cfg.clone());
        let reference = times.map(|t| linear.seek(t).to_vec());
        let mut random = Flow::new(cfg);
        for frame in [5, 2, 8, 3, 4, 0, 7, 1, 1, 6, 5] {
            let pixels = random.seek(times[frame]);
            assert!(
                pixels == reference[frame],
                "{mode:?} differs at frame {frame}"
            );
        }
    }
}

#[test]
fn transparent_bounds_and_straight_color() {
    for mode in MODES {
        let mut cfg = settings(mode);
        cfg.turbulence = 3.0;
        cfg.wind = -1.0;
        let n = cfg.resolution;
        let mut flow = Flow::new(cfg);
        for t in [-1.0, 0.0, 1.0, 2.0, f32::NAN, f32::INFINITY] {
            assert!(flow.seek(t).iter().all(|&p| p == [0.0; 4]));
        }
        for t in [0.02, 0.35, 0.625, 0.80, 0.96] {
            let pixels = flow.seek(t);
            assert_eq!(pixels.len(), n * n);
            for (i, &[r, g, b, a]) in pixels.iter().enumerate() {
                assert!([r, g, b, a].into_iter().all(|x| x.is_finite() && x >= 0.));
                assert!(a <= 1.0);
                if mode != Mode::Fire {
                    assert!(r == g && g == b && b <= 1.0);
                } else {
                    assert!(r >= g && g >= b);
                }
                if i % n == 0 || i % n == n - 1 || i / n == 0 || i / n == n - 1 {
                    assert_eq!(a, 0.0);
                }
            }
            if t == 0.35 {
                assert!(pixels.iter().any(|p| p[3] > 0.25));
                if mode == Mode::Fire {
                    assert!(
                        pixels
                            .iter()
                            .any(|p| p[0] > 1.0 && p[3] > 0.2 && p[3] < 0.8)
                    );
                }
            }
        }
    }
}

fn center(frame: &[[f32; 4]], n: usize) -> [f32; 3] {
    let mut mass = 0.;
    let mut weighted = [0.0; 3];
    for (i, &[_, _, _, a]) in frame.iter().enumerate() {
        let x = (i % n) as f32 / n as f32 - 0.5;
        let y = (i / n) as f32 / n as f32 - 0.5;
        weighted[0] += a * x;
        weighted[1] += a * y;
        weighted[2] += a * (x * x + y * y);
        mass += a;
    }
    weighted.map(|v| v / mass)
}

#[test]
fn plumes_rise_and_ink_spreads() {
    for mode in MODES {
        let cfg = settings(mode);
        let n = cfg.resolution;
        let mut flow = Flow::new(cfg);
        let early = center(flow.seek(0.08), n);
        let late = center(flow.seek(0.62), n);
        if mode == Mode::Ink {
            assert!(late[2] > early[2] * 2.0);
        } else {
            assert!(early[1] > 0.22 && late[1] < early[1] - 0.09);
        }
    }
}

#[test]
fn retiming_preserves_the_animation_and_seeds_change_it() {
    let cfg = settings(Mode::Smoke);
    let mut flow = Flow::new(cfg.clone());
    let mut slower = Flow::new(Config {
        duration: 2.,
        ..cfg.clone()
    });
    let mut other = Flow::new(Config {
        seed: cfg.seed + 1,
        ..cfg
    });
    let original = flow.seek(0.41);
    assert!(original == slower.seek(0.82));
    assert!(original != other.seek(0.41));
}

#[test]
fn invalid_durations_and_tiny_grids_stay_transparent() {
    for (resolution, duration) in [(0, 1.), (4, 1.), (42, 0.), (42, -1.), (42, f32::NAN)] {
        let mut flow = Flow::new(Config {
            resolution,
            duration,
            ..settings(Mode::Ink)
        });
        let pixels = flow.seek(0.4);
        assert_eq!(pixels.len(), resolution * resolution);
        assert!(pixels.iter().all(|&p| p == [0.; 4]));
    }
}

#[test]
fn opposite_winds_move_plumes_apart() {
    for mode in MODES {
        let cfg = settings(mode);
        let n = cfg.resolution;
        let mut left = Flow::new(Config {
            wind: -1.0,
            ..cfg.clone()
        });
        let mut right = Flow::new(Config { wind: 1.0, ..cfg });
        assert!(center(left.seek(0.6), n)[0] < center(right.seek(0.6), n)[0]);
    }
}
