use crate::{Config, Mode, ramp, solver::Cell};
use std::f32::consts::TAU;

struct Random(u64);

impl Random {
    fn value(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.0
    }
}

pub(super) struct Forcing {
    /// Two independent divergence-free gust fields, blended over time.
    pub eddies: Vec<[f32; 4]>,
    pub current: Vec<[f32; 2]>,
    pub retention: Vec<f32>,
    phase: [f32; 16],
}

impl Forcing {
    pub fn new(cfg: &Config) -> Self {
        let n = cfg.resolution;
        let mut rng = Random(cfg.seed);
        let phase = std::array::from_fn(|_| rng.value() * TAU);
        let mut eddies = vec![[0.0; 4]; n * n];
        // Differentiate a scalar streamfunction at several length scales.
        for axis in [0, 2] {
            for (scale, gain) in [(5, 0.16), (11, 0.11), (23, 0.075), (39, 0.04)] {
                let m = scale + 1;
                let values: Vec<_> = (0..m * m).map(|_| rng.value() - 0.5).collect();
                let freq = scale as f32 / n as f32;
                for (i, motion) in eddies.iter_mut().enumerate() {
                    let x = (i % n) as f32 * freq;
                    let y = (i / n) as f32 * freq;
                    let j = x as usize + y as usize * m;
                    let [a, b, c, d] = [values[j], values[j + 1], values[j + m], values[j + m + 1]];
                    let (u, v) = (x.fract(), y.fract());
                    let cross = a - b - c + d;
                    let sx = (b - a + cross * ramp(0., 1., v)) * (6. * u * (1. - u));
                    let sy = (c - a + cross * ramp(0., 1., u)) * (6. * v * (1. - v));
                    motion[axis] += gain * sy;
                    motion[axis + 1] -= gain * sx;
                }
            }
        }
        let mut current = vec![[0.; 2]; n * n];
        let mut retention = vec![1.0; n * n];
        let spin = cfg.turbulence.sqrt();
        let ink = cfg.mode == Mode::Ink;
        let fire = cfg.mode == Mode::Fire;
        for (i, uv) in current.iter_mut().enumerate() {
            let x = ((i % n) as f32 + 0.5) / n as f32 - 0.5;
            let y = ((i / n) as f32 + 0.5) / n as f32;
            // Dissolve the dye gradually in open water/air near the perimeter.
            let extent = if ink {
                (x * x + (y - 0.5).powi(2)).sqrt()
            } else {
                x.abs().max(0.5 - y)
            };
            retention[i] = 1.0 - 0.16 * ramp(0.31, 0.474, extent);
            if ink {
                let dy = y - 0.5;
                let r2 = x * x + dy * dy;
                let speed = 8.4 * (-r2 * 37.).exp();
                let spin = (phase[11].sin().signum() * 6.1) * (-r2 * 17.).exp() * spin;
                *uv = [x * speed - dy * spin, dy * speed + x * spin];
            } else {
                let width = if fire { 0.10 } else { 0.132 };
                let center = x + spin * 0.056 * (phase[6] + y * 15.).sin();
                let speed = if fire { 1.0 } else { 0.62 };
                let jet = (-(center / width).powi(2)).exp();
                uv[1] = -speed * jet * ramp(0.18, 0.6, y);
            }
        }
        // A few large counter-rotating eddies catch the plume and fold dye
        // around it. Smaller structure develops by vorticity confinement.
        let count = if ink {
            7 + (phase[14] * 0.6) as usize
        } else {
            6
        };
        for j in 0..count {
            let sign = if j % 2 == 0 { -1. } else { 1. };
            let (x, y, radius, gain) = if ink {
                let a = phase[11] + (j as f32 + 0.125 * phase[j]) * TAU / count as f32;
                let radius = 0.051 + 0.007 * phase[j + 1];
                let r = 0.164 + 0.014 * phase[j + 2];
                let sign = if phase[j + 4] < 1.1 { -sign } else { sign };
                (
                    0.5 + r * a.cos(),
                    0.5 + r * a.sin(),
                    radius,
                    sign * (0.31 + phase[j + 3] * 0.065),
                )
            } else {
                let dir = if j == 2 || j == 3 { -sign } else { sign };
                (
                    0.5 + sign * (0.068 + 0.015 * phase[j]),
                    0.69 - 0.092 * j as f32 + 0.014 * phase[j + 1],
                    0.058 + 0.008 * phase[j + 2],
                    dir * (0.22 + 0.037 * phase[j + 3]),
                )
            };
            let speed = gain * spin.min(1.24) * 1.6487;
            for (i, uv) in current.iter_mut().enumerate() {
                let dx = (((i % n) as f32 + 0.5) / n as f32 - x) / radius;
                let dy = (((i / n) as f32 + 0.5) / n as f32 - y) / radius;
                let k = speed * (-0.5 * (dx * dx + dy * dy)).exp();
                uv[0] -= dy * k;
                uv[1] += dx * k;
            }
        }
        Self {
            eddies,
            current,
            retention,
            phase,
        }
    }

    pub fn emit(&self, cells: &mut [Cell], cfg: &Config, t: f32) {
        let p = &self.phase;
        let n = cfg.resolution;
        let strength = cfg.turbulence.sqrt();
        if cfg.mode == Mode::Ink {
            let injection = 1.0 - ramp(0.02, 0.22, t);
            if injection <= 0.0 {
                return;
            }
            let turn = if p[15] > TAU * 0.5 { 1. } else { -1. };
            for j in 0..11 {
                let a = p[0] + j as f32 * (TAU / 11.) + p[j + 1] * 0.064 + turn * t * 2.2;
                let (s, c) = a.sin_cos();
                let r = 0.027 + p[j + 3] * 0.009;
                let speed = (1.0 + 0.14 * p[j + 2]) * injection;
                let spin = strength * turn * 0.80;
                let density = injection * (0.52 + 0.48 * (p[j + 2] + 91. * t).cos()).powi(3);
                splat(
                    cells,
                    n,
                    [0.5 + r * c, 0.5 + r * s],
                    [0.017 + 0.011 * s.abs(), 0.017 + 0.011 * c.abs()],
                    [(c - s * spin) * speed, (s + c * spin) * speed],
                    [density, density],
                    injection * 0.65,
                );
            }
            splat(
                cells,
                n,
                [0.5, 0.5],
                [0.032, 0.032],
                [0.0, 0.0],
                [
                    0.022 * injection,
                    (0.5 + 0.48 * (p[2] + t * 102.).sin()) * injection,
                ],
                0.0,
            );
            return;
        }
        let fire = cfg.mode == Mode::Fire;
        let injection = if fire {
            1. - ramp(0.62, 0.82, t)
        } else {
            1. - ramp(0.22, 0.58, t)
        };
        if injection <= 0.0 {
            return;
        }
        let sway = (p[0] + t * 29.).sin() * 0.16 + (p[1] + t * 57.).sin() * 0.1;
        let w = if fire { 0.096 } else { 0.086 };
        // A soft base binds the hotter, faster tendrils at the source.
        let core = if fire {
            0.64 + 0.12 * (p[9] + t * 54.).sin()
        } else {
            0.13
        };
        for j in 0..3 {
            let offset = j as f32 - 1.;
            let y = 0.845 + 0.008 * (p[j + 5] + t * 35.).sin();
            let x = 0.5 + 0.093 * sway + 0.051 * offset;
            let root = core * injection * (1. - 0.28 * offset.abs());
            splat(
                cells,
                n,
                [x, y],
                [w * 0.86, 0.039],
                [sway * 1.6, -1.16],
                [root, root],
                0.29 * injection,
            );
        }
        for j in 0..7 {
            let side = (j as f32 - 3.0) / 3.0;
            let pulse = 0.5 + 0.5 * (p[j + 2] + t * (55. + p[j + 3] * 11.)).sin();
            let x = 0.5
                + side * w * (0.76 + 0.17 * pulse)
                + (p[j + 5] + 41. * t).sin() * 0.016
                + sway * 0.072;
            let y = 0.842 - 0.017 * pulse + 0.014 * (p[j + 7] + t * 56.).cos();
            let vx =
                sway * strength * 1.7 + side * 0.06 + 0.56 * (p[j + 4] + t * 51.).sin() * strength;
            let vy = if fire { -1.90 } else { -1.35 };
            let vy = vy * (1.0 - side.abs() * 0.33 + 0.44 * pulse);
            let fuel = injection * (0.14 + 0.86 * pulse * pulse) * (1. - side.abs() * 0.30);
            let heat = fuel * (0.95 + pulse * 0.50);
            let size = w * (0.17 + 0.18 * pulse);
            splat(
                cells,
                n,
                [x, y],
                [size, 0.025 + pulse * 0.014],
                [vx, vy],
                [fuel, heat],
                0.50 * injection,
            );
        }
    }
}

fn splat(
    cells: &mut [Cell],
    n: usize,
    center: [f32; 2],
    radius: [f32; 2],
    velocity: [f32; 2],
    dye: [f32; 2],
    push: f32,
) {
    let side = n as f32;
    let [x, y] = center.map(|v| v * side - 0.5);
    let [rx, ry] = radius.map(|v| v * side);
    for row in (y - ry) as usize..=((y + ry) as usize).min(n - 1) {
        let dy = (row as f32 - y) / ry;
        for col in (x - rx) as usize..=((x + rx) as usize).min(n - 1) {
            let dx = (col as f32 - x) / rx;
            let q = (1. - dx * dx - dy * dy).max(0.);
            let weight = q * q;
            let dst = &mut cells[row * n + col];
            dst.u += (velocity[0] - dst.u) * weight * push;
            dst.v += (velocity[1] - dst.v) * weight * push;
            dst.d = dst.d.max(dye[0] * weight);
            dst.h = dst.h.max(dye[1] * weight);
        }
    }
}
