#![doc = include_str!("../README.md")]

mod solver;
mod source;

use solver::Grid;
use source::Forcing;

/// Select the emission, forces, dissipation and transfer function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Smoke,
    Fire,
    Ink,
}

/// Controls for a single clip. Time is measured from the start of the clip.
#[derive(Clone, Debug)]
pub struct Config {
    pub mode: Mode,
    pub seed: u64,
    /// Side length of the square grid and output image, in pixels.
    pub resolution: usize,
    /// Horizontal drift, from -1 (left) to 1 (right).
    pub wind: f32,
    /// Curl and stirring strength, from 0 to 3.
    pub turbulence: f32,
    /// Length of the entire effect in seconds.
    pub duration: f32,
}

// Integrate a normalized lifetime so changing duration retimes the clip.
const STEPS: usize = 96;
// Allow emission to join up before the first visible frame.
const WARMUP: usize = 4;
const STRIDE: usize = 12;
const DT: f32 = 1.0 / STEPS as f32;

/// One animation instance. Reuse across frames to keep the solver and checkpoints.
pub struct Flow {
    config: Config,
    forcing: Forcing,
    grid: Grid,
    snapshots: Vec<Vec<solver::Cell>>,
    step: usize,
    pixels: Vec<[f32; 4]>,
    shaded_at: Option<f32>,
}

impl Flow {
    /// Build a new simulation. Typical resolutions are 112 to 192.
    pub fn new(mut config: Config) -> Self {
        let n = config.resolution;
        config.wind = finite_or(config.wind, 0.0).clamp(-1.0, 1.0);
        config.turbulence = finite_or(config.turbulence, 1.0).clamp(0.0, 3.0);
        let forcing = Forcing::new(&config);
        let grid = Grid::new(&config, &forcing);
        Self {
            config,
            forcing,
            snapshots: vec![grid.current.clone()],
            grid,
            step: 0,
            pixels: vec![[0.0; 4]; n * n],
            shaded_at: None,
        }
    }

    /// Sample at an absolute time in seconds, in any order. Rows run top to bottom.
    /// RGB is scene-linear, straight (unassociated) and may exceed 1 for fire.
    /// Alpha is in [0, 1]. Times outside the clip return transparent black.
    pub fn seek(&mut self, seconds: f32) -> &[[f32; 4]] {
        // A repeated sample (e.g. a color edit) has the same immutable
        // simulation inputs and interpolation weights.
        if self.shaded_at == Some(seconds) {
            return &self.pixels;
        }
        self.shaded_at = Some(seconds);
        let t = seconds / self.config.duration;
        let n = self.config.resolution;
        if n < 8 || !(t > 0.0 && t < 1.0 && seconds > 0.0) {
            self.pixels.fill([0.0; 4]);
            return &self.pixels;
        }
        let frame = WARMUP as f32 + t * (STEPS - WARMUP) as f32;
        let lower = frame as usize;
        // 'step' labels the later of the two states used for interpolation.
        // Restore at or before the earlier state so both frames are regenerated.
        let checkpoint = (lower / STRIDE).min(self.snapshots.len() - 1);
        let saved = checkpoint * STRIDE;
        if self.step > lower + 1 || self.step < saved {
            self.grid
                .current
                .copy_from_slice(&self.snapshots[checkpoint]);
            self.step = saved;
        }
        while self.step <= lower {
            self.grid.advance(&self.config, &self.forcing, self.step);
            self.step += 1;
            if self.step == STRIDE * self.snapshots.len() && self.step < STEPS {
                self.snapshots.push(self.grid.current.clone());
            }
        }
        self.grid
            .shade(&self.config, t, frame.fract(), &mut self.pixels);
        &self.pixels
    }
}

fn finite_or(x: f32, fallback: f32) -> f32 {
    if x.is_finite() { x } else { fallback }
}

fn ramp(start: f32, end: f32, t: f32) -> f32 {
    let u = ((t - start) / (end - start)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}
