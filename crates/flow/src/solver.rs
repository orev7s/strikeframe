use crate::{Config, DT, Mode, ramp, source::Forcing};

#[derive(Clone, Copy, Default)]
pub(super) struct Cell {
    // Velocity in sprite widths per lifetime. Positive v points down.
    pub u: f32,
    pub v: f32,
    // Density, plus heat (or a secondary ink concentration).
    pub d: f32,
    pub h: f32,
}

pub(super) struct Grid {
    pub current: Vec<Cell>,
    previous: Vec<Cell>,
    curl: Vec<f32>,
    divergence: Vec<f32>,
    pressure: Vec<f32>,
    temp: Vec<f32>,
}

impl Grid {
    pub fn new(cfg: &Config, forcing: &Forcing) -> Self {
        let size = cfg.resolution * cfg.resolution;
        let mut current = vec![Cell::default(); size];
        let noise = cfg.turbulence.sqrt();
        for ((c, e), j) in current
            .iter_mut()
            .zip(&forcing.eddies)
            .zip(&forcing.current)
        {
            c.u = e[0] * noise + cfg.wind * 0.18 + j[0];
            c.v = e[1] * noise + j[1]
                - match cfg.mode {
                    Mode::Ink => 0.0,
                    Mode::Smoke => 0.24,
                    Mode::Fire => 0.36,
                };
        }
        if cfg.resolution >= 8 {
            forcing.emit(&mut current, cfg, 0.0);
        }
        Self {
            current,
            previous: vec![Cell::default(); size],
            curl: vec![0.0; size],
            divergence: vec![0.0; size],
            pressure: vec![0.0; size],
            temp: vec![0.0; size],
        }
    }

    pub fn advance(&mut self, cfg: &Config, forcing: &Forcing, step: usize) {
        let t = (step + 1) as f32 * DT;
        self.transport(cfg, forcing);
        self.stir(cfg, forcing, t);
        forcing.emit(&mut self.current, cfg, t);
        self.project(cfg.resolution);
    }

    fn transport(&mut self, cfg: &Config, forcing: &Forcing) {
        std::mem::swap(&mut self.previous, &mut self.current);
        let n = cfg.resolution;
        let scale = DT * n as f32;
        let grid = &self.previous;
        let (damping, cooling) = match cfg.mode {
            Mode::Ink => (0.60, 2.2),
            Mode::Smoke => (1.95, 3.7),
            Mode::Fire => (3.2, 5.3),
        };
        let damp = 1.0 - DT * damping;
        let cool = 1.0 - DT * cooling;
        // Trace characteristics through the midpoint velocity at a half-step.
        for (y, row) in self.current.chunks_exact_mut(n).enumerate() {
            for (x, dst) in row.iter_mut().enumerate() {
                let i = n * y + x;
                let x = x as f32;
                let y = y as f32;
                let c = grid[i];
                let mid = sample(grid, n, x - c.u * (0.5 * scale), y - c.v * (0.5 * scale));
                let q = sample_dye(grid, n, x - mid.u * scale, y - mid.v * scale);
                *dst = Cell {
                    u: q.u,
                    v: q.v,
                    d: q.d * damp * forcing.retention[i],
                    h: q.h * cool * forcing.retention[i],
                };
            }
        }
    }

    fn stir(&mut self, cfg: &Config, forcing: &Forcing, t: f32) {
        let n = cfg.resolution;
        let g = &mut self.current;
        let range = interior(n);
        for i in range.clone() {
            self.curl[i] = 0.5 * (g[i + 1].v - g[i - 1].v - g[i + n].u + g[i - n].u);
        }
        let (lift, rise, drag, wind) = match cfg.mode {
            Mode::Smoke => (3.4, 0.22, 3.4, 0.34),
            Mode::Fire => (6.1, 0.31, 4.8, 0.54),
            Mode::Ink => (0.0, 0.0, 4.7, 0.080),
        };
        let strength = cfg.turbulence.sqrt();
        let (s, c) = (t * 7.3).sin_cos();
        let gain = strength * 2.65;
        let flow = match cfg.mode {
            Mode::Smoke => 0.76 * (1. - ramp(0.22, 0.66, t)),
            Mode::Fire => 0.7 * (1. - ramp(0.65, 0.88, t)),
            Mode::Ink => 0.45 * (1. - ramp(0.12, 0.46, t)),
        };
        let vort = 0.148 * strength;
        for i in range {
            // Boost rotation around local curl maxima lost to interpolation.
            let gx = self.curl[i + 1].abs() - self.curl[i - 1].abs();
            let gy = self.curl[i + n].abs() - self.curl[i - n].abs();
            let k = self.curl[i] * vort / (gx * gx + gy * gy + 0.000001).sqrt();
            let cell = &mut g[i];
            let e = forcing.eddies[i];
            let a = gain * (c * e[0] + s * e[2]) + cfg.wind * wind + forcing.current[i][0] * flow;
            let b = gain * (c * e[1] + s * e[3]) - rise + forcing.current[i][1] * flow;
            cell.u += k * gy + DT * drag * (a - cell.u);
            cell.v += -k * gx + DT * (drag * (b - cell.v) - lift * cell.h);
        }
    }

    fn project(&mut self, n: usize) {
        let g = &mut self.current;
        let range = interior(n);
        for i in range.clone() {
            self.divergence[i] = -0.5 * (g[i + 1].u - g[i - 1].u + g[i + n].v - g[i - n].v);
        }
        self.pressure.fill(0.);
        for _ in 0..8 {
            let p = &self.pressure;
            // Iterate contiguously so the stencil vectorizes. Clear the end
            // columns before the next pass to keep the pressure boundary open.
            for i in n + 1..g.len() - n - 1 {
                self.temp[i] =
                    0.25 * (p[i - 1] + p[i + 1] + p[i - n] + p[i + n] + self.divergence[i]);
            }
            for row in self.temp.chunks_exact_mut(n) {
                row[0] = 0.;
                row[n - 1] = 0.;
            }
            std::mem::swap(&mut self.temp, &mut self.pressure);
        }
        let p = &self.pressure;
        for i in range {
            g[i].u -= 0.5 * (p[i + 1] - p[i - 1]);
            g[i].v -= 0.5 * (p[i + n] - p[i - n]);
        }
    }

    pub fn shade(&self, cfg: &Config, t: f32, f: f32, pixels: &mut [[f32; 4]]) {
        let n = cfg.resolution;
        let end = match cfg.mode {
            Mode::Smoke => 0.62,
            Mode::Fire => 0.73,
            Mode::Ink => 0.56,
        };
        let envelope = ramp(0.0, 0.055, t) * (1. - ramp(end, 1., t));
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let a = self.previous[i];
            let b = self.current[i];
            let d = a.d + f * (b.d - a.d);
            let h = a.h + f * (b.h - a.h);
            *pixel = [0.; 4];
            if d < 0.0001 {
                continue;
            }
            let x = i % n;
            let y = i / n;
            let edge = x.min(n - 1 - x).min(y).min(n - 1 - y);
            if edge < 2 {
                continue;
            }
            let mask = envelope * ramp(0.025, 0.14, edge as f32 / n as f32);
            if mask == 0.0 {
                continue;
            }
            *pixel = match cfg.mode {
                Mode::Smoke => {
                    let above = i + 2 - 2 * n;
                    let below = i - 2 + 2 * n;
                    let slope = (self.previous[below].d - self.previous[above].d) * (1. - f)
                        + (self.current[below].d - self.current[above].d) * f;
                    let alpha = (3.7 * d / (1. + 3.1 * d)) * mask;
                    let value = (0.56 + 0.36 * d + 1.1 * slope).clamp(0.24, 1.0);
                    [value, value, value, alpha]
                }
                Mode::Fire => {
                    let heat = (1.28 * h + 0.14 * d).min(1.);
                    let alpha = ramp(0.045, 0.36, heat) * mask;
                    if alpha == 0.0 {
                        continue;
                    }
                    [
                        0.56 + 5. * heat,
                        2.52 * heat * heat,
                        heat.powi(5) * 0.66,
                        alpha,
                    ]
                }
                Mode::Ink => {
                    let alpha = (d * 4.8 / (1. + 3.90 * d)).min(1.) * mask;
                    let value = (0.47 + 0.64 * d + 0.84 * h).min(1.);
                    [value, value, value, alpha]
                }
            };
        }
    }
}

#[inline]
fn interior(n: usize) -> impl Iterator<Item = usize> + Clone {
    (1..n - 1).flat_map(move |y| y * n + 1..(y + 1) * n - 1)
}

#[inline]
fn sample(field: &[Cell], n: usize, x: f32, y: f32) -> Cell {
    let hi = (n - 2) as f32;
    let x = x.clamp(1., hi);
    let y = y.clamp(1., hi);
    let i = x as usize + y as usize * n;
    let u = x - (x as usize) as f32;
    let v = y - (y as usize) as f32;
    blend(
        blend(field[i], field[i + 1], u),
        blend(field[i + n], field[i + n + 1], u),
        v,
    )
}

#[inline]
fn blend(a: Cell, b: Cell, t: f32) -> Cell {
    Cell {
        u: a.u + (b.u - a.u) * t,
        v: a.v + (b.v - a.v) * t,
        d: a.d + (b.d - a.d) * t,
        h: a.h + (b.h - a.h) * t,
    }
}

// Bicubic dye transport retains thin folds that repeated bilinear filtering
// would erase. Bound corrections by the donor cells to prevent ringing.
#[inline]
fn sample_dye(field: &[Cell], n: usize, x: f32, y: f32) -> Cell {
    let hi = (n - 3) as f32;
    let x = x.clamp(1., hi);
    let y = y.clamp(1., hi);
    let i = x as usize + y as usize * n;
    let u = x - (x as usize) as f32;
    let v = y - (y as usize) as f32;
    let a = field[i];
    let b = field[i + 1];
    let c = field[i + n];
    let d = field[i + n + 1];
    let mut out = blend(blend(a, b, u), blend(c, d, u), v);
    if out.d < 0.00001 {
        return out;
    }
    let row = |j: usize| {
        let l = field[j - 1];
        let m = field[j];
        let r = field[j + 1];
        let s = field[j + 2];
        [cubic(l.d, m.d, r.d, s.d, u), cubic(l.h, m.h, r.h, s.h, u)]
    };
    let [r0, r1, r2, r3] = [i - n, i, i + n, i + n * 2].map(row);
    let interp = |channel: usize, l: f32, m: f32, r: f32, s: f32| {
        cubic(r0[channel], r1[channel], r2[channel], r3[channel], v)
            .clamp(l.min(m).min(r).min(s), l.max(m).max(r).max(s))
    };
    out.d = interp(0, a.d, b.d, c.d, d.d);
    out.h = interp(1, a.h, b.h, c.h, d.h);
    out
}

#[inline]
fn cubic(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    b + 0.5 * t * ((c - a) + t * ((2. * a - 5. * b + 4. * c - d) + t * (3. * (b - c) + d - a)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_reduces_divergence() {
        let n = 48;
        let cfg = Config {
            mode: Mode::Ink,
            seed: 9,
            resolution: n,
            wind: 0.,
            turbulence: 1.,
            duration: 1.8,
        };
        let mut grid = Grid::new(&cfg, &Forcing::new(&cfg));
        let error = |g: &[Cell]| {
            interior(n)
                .map(|i| (g[i + 1].u - g[i - 1].u + g[i + n].v - g[i - n].v).powi(2))
                .sum::<f32>()
        };
        let before = error(&grid.current);
        grid.project(n);
        assert!(error(&grid.current) < before);
    }

    #[test]
    fn cubic_transport_does_not_introduce_extrema() {
        let n = 12;
        let mut cells = vec![Cell::default(); n * n];
        for c in &mut cells[n * 4..n * 6] {
            c.d = 0.75;
            c.h = 0.45;
        }
        for k in 0..100 {
            let sample = sample_dye(&cells, n, 4.25, k as f32 * 0.1);
            assert!((0.0..=0.75).contains(&sample.d));
            assert!((0.0..=0.45).contains(&sample.h));
        }
    }
}
