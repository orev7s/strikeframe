//! The waveform and spectrogram share an absolute, sample-accurate clock.
use super::{
    number,
    picture::{Color, GOLD, INK, Image, MINT, MUTED, PAPER},
};
use glam::Vec2;
use serde_json::{Value, json};
use std::{f32::consts::TAU, path::Path};
use strike_sound::{Mix, SAMPLE_RATE};
use strikeframe::scene::{Result, Scene};

pub fn mix(scene: &Scene) -> Result<Mix> {
    strike_sound::mix(&scene.sounds, scene.duration, &scene.base)
}

pub fn compare(a: &Mix, b: &Mix) -> Value {
    // Compare what survives publication to a 24-bit WAV. Floating-point
    // residuals below the output precision should not create a false edit.
    const SCALE: f32 = 8_388_608.;
    let sample = |x: f32| (x * SCALE).round().clamp(-SCALE, SCALE - 1.);
    let mut squared = 0.;
    let mut peak = 0_f32;
    let mut first = None;
    let mut last = None;
    let n = a.samples.len().max(b.samples.len());
    for i in 0..n {
        let x = a.samples.get(i).copied().unwrap_or_default();
        let y = b.samples.get(i).copied().unwrap_or_default();
        for k in 0..2 {
            let d = (sample(x[k]) - sample(y[k])).abs() / SCALE;
            peak = peak.max(d);
            squared += f64::from(d).powi(2);
            if d > 0. {
                first.get_or_insert(i);
                last = Some(i);
            }
        }
    }
    let time = |i: usize| i as f64 / f64::from(SAMPLE_RATE);
    let (ra, rb) = (&a.report, &b.report);
    let levels = ra.peak > 0. && rb.peak > 0.;
    json!({
        "sample_rate":SAMPLE_RATE,"pcm_bits":24,"changed":first.is_some(),"first_change_s":first.map(time),"last_change_s":last.map(time),
        "difference_peak":peak,"difference_rms":(squared/(n*2) as f64).sqrt(),
        "peak_db_delta":levels.then(||number(rb.peak_db-ra.peak_db)),
        "rms_db_delta":levels.then(||number(rb.rms_db-ra.rms_db)),
        "peak_shift_ms":ra.peak_time.zip(rb.peak_time).map(|(x,y)| number((y-x)*1000.)),
        "before":ra,"after":rb,
    })
}

// One complex transform gives two real stereo spectra. Averaging mirrored
// powers avoids cancellation even for signals with opposite polarity.
struct Spectrum {
    window: Vec<f32>,
    twiddle: Vec<Vec2>,
    input: Vec<Vec2>,
    power: Vec<f32>,
}

impl Spectrum {
    fn new(n: usize) -> Self {
        let phase = |k| TAU * k as f32 / n as f32;
        Self {
            window: (0..n)
                .map(|i| (0.5 - 0.5 * phase(i).cos()) * (4. / n as f32))
                .collect(),
            twiddle: (0..n / 2).map(|i| Vec2::from_angle(-phase(i))).collect(),
            input: vec![Vec2::ZERO; n],
            power: vec![0.; n / 2 + 1],
        }
    }
    fn at(&mut self, samples: &[[f32; 2]], center: usize) -> &[f32] {
        let n = self.input.len();
        let shift = usize::BITS - n.ilog2();
        for (i, &weight) in self.window.iter().enumerate() {
            let index = (center + i).wrapping_sub(n / 2);
            let lr = samples.get(index).copied().unwrap_or_default();
            self.input[i.reverse_bits() >> shift] = Vec2::from_array(lr) * weight;
        }
        let mut step = 2;
        while step <= n {
            for block in self.input.chunks_exact_mut(step) {
                let (lo, hi) = block.split_at_mut(step / 2);
                for (k, (x, y)) in lo.iter_mut().zip(hi).enumerate() {
                    let term = self.twiddle[k * (n / step)].rotate(*y);
                    *y = *x - term;
                    *x += term;
                }
            }
            step *= 2;
        }
        for (k, p) in self.power.iter_mut().enumerate() {
            // The mirrored pair contains two copies of the sum of channel
            // powers. DC and Nyquist have no separate negative frequency.
            let gain = if k == 0 || k == n / 2 { 0.0625 } else { 0.25 };
            *p = (self.input[k].length_squared() + self.input[(n - k) % n].length_squared()) * gain;
        }
        &self.power
    }
}

fn heat(db: f32) -> Color {
    let colors = [
        [14., 19., 32.],
        [30., 34., 76.],
        [89., 49., 127.],
        [179., 62., 130.],
        [244., 102., 83.],
        [255., 185., 91.],
        [255., 247., 203.],
    ];
    let t = ((db + 90.) / 15.).clamp(0., 6.);
    let i = (t as usize).min(5);
    let mix = |k: usize| (colors[i][k] + (colors[i + 1][k] - colors[i][k]) * (t - i as f32)) as u8;
    [mix(0), mix(1), mix(2), 255]
}

const X: usize = 76;
const W: usize = 1000;
const Y: usize = 210;
const H: usize = 218;
const PANEL: Color = [21, 29, 40, 255];
const GRID: Color = [48, 63, 81, 255];

fn spectrum(img: &mut Image, samples: &[[f32; 2]]) {
    let n = (samples.len() / 12).next_power_of_two().clamp(512, 4096);
    let mut fft = Spectrum::new(n);
    let bin =
        |row: f32| 20000. * (40_f32 / 20000.).powf(row / H as f32) * n as f32 / SAMPLE_RATE as f32;
    let bins: Vec<_> = (0..H)
        .map(|r| (bin(r as f32), bin((r + 1) as f32)))
        .collect();
    for col in 0..W {
        let power = fft.at(samples, (2 * col + 1) * samples.len() / (W * 2));
        for (r, &(high, low)) in bins.iter().enumerate() {
            let mid = (high + low) * 0.5;
            let k = mid as usize;
            let mut p = power[k] + (power[k + 1] - power[k]) * (mid - k as f32);
            // Max-pool wide high-frequency bands to preserve narrow transients.
            if high - low > 1. {
                p = power[low.ceil() as usize..=high as usize]
                    .iter()
                    .copied()
                    .fold(p, f32::max);
            }
            img.rect(X + col, Y + r, 1, 1, heat(10. * p.max(1e-12).log10()));
        }
    }
    for (hz, label) in [
        (16000., "16K"),
        (8000., "8K"),
        (4000., "4K"),
        (2000., "2K"),
        (1000., "1K"),
        (500., "500"),
        (250., "250"),
        (100., "100"),
        (50., "50"),
    ] {
        let y = Y + ((20000_f32 / hz).ln() / 500_f32.ln() * H as f32).round() as usize;
        img.text(X - 14 - label.len() * 12, y - 7, label, 2, MUTED);
        img.rect(X - 7, y, 5, 1, MUTED);
    }
}

fn waveform(img: &mut Image, mix: &Mix, n: usize, offset: usize) {
    for (ch, center) in [offset + 84, offset + 158].into_iter().enumerate() {
        img.rect(X, center - 35, W, 71, PANEL);
        img.text(
            X - 26,
            center - 7,
            if ch == 0 { "L" } else { "R" },
            2,
            MUTED,
        );
        for tick in 1..8 {
            img.rect(X + tick * W / 8, center - 35, 1, 71, GRID);
        }
        img.rect(X, center, W, 1, GRID);
        for col in 0..W {
            let start = col * n / W;
            if start >= mix.samples.len() {
                break;
            }
            let end = ((col + 1) * n / W).max(start + 1).min(mix.samples.len());
            let mut low = 0_f32;
            let mut high = 0_f32;
            let mut sum = 0.;
            for frame in &mix.samples[start..end] {
                high = high.max(frame[ch]);
                low = low.min(frame[ch]);
                sum += frame[ch] * frame[ch];
            }
            if low == high {
                continue;
            }
            let y = |v: f32| (center as f32 - 34. * v.clamp(-1., 1.)).round() as usize;
            let rms = (sum / (end - start) as f32).sqrt();
            img.rect(
                X + col,
                y(high),
                1,
                y(low) - y(high) + 1,
                [48, 151, 159, 255],
            );
            let (top, bottom) = (y(high.min(rms)), y(low.max(-rms)));
            img.rect(X + col, top, 1, bottom - top + 1, MINT);
        }
    }
}

fn time_axis(img: &mut Image, duration: f32, y: usize) {
    for tick in 0..=8 {
        let col = X + tick * (W - 1) / 8;
        let label = format!("{:.3}", duration * tick as f32 / 8.);
        img.rect(col, y, 1, 8, MUTED);
        img.text(col - label.len() * 6, y + 15, &label, 2, MUTED);
    }
    img.text(X - 62, y + 15, "S", 2, PAPER);
}

/// When a comparison has no visual tracks, show the two signals on one
/// timeline and a common full-scale axis instead of repeated empty plates.
pub fn pair(path: &Path, a: &Mix, b: &Mix, times: &[f32]) -> Result<()> {
    let mut img = Image::new(X + W + 40, 458, INK);
    let n = a.samples.len().max(b.samples.len());
    for (mix, name, offset) in [(a, "A", 0), (b, "B", 210)] {
        let m = &mix.report;
        let label = format!(
            "{name}   PEAK {:.1} DBFS    RMS {:.1} DBFS",
            m.peak_db, m.rms_db
        );
        img.text(X, offset + 17, &label, 2, PAPER);
        for &t in times {
            let col = X + ((t * SAMPLE_RATE as f32).round() as usize * W / n).min(W - 1);
            img.rect(col - 1, offset + 40, 3, 6, MINT);
        }
        if let Some(t) = m.peak_time {
            img.text(
                X + W - 230,
                offset + 17,
                &format!("PEAK AT {t:.4} S"),
                2,
                GOLD,
            );
            let col = X + ((t * SAMPLE_RATE as f32).round() as usize * W / n).min(W - 1);
            img.rect(col - 3, offset + 42, 7, 4, GOLD);
        }
        waveform(&mut img, mix, n, offset);
    }
    time_axis(&mut img, n as f32 / SAMPLE_RATE as f32, 407);
    img.save(path)
}

pub fn chart(path: &Path, mix: &Mix, scene: &Scene, times: &[f32]) -> Result<()> {
    let mut img = Image::new(X + W + 40, Y + H + 48, INK);
    let m = &mix.report;
    img.text(
        X,
        17,
        &format!("PEAK {:.1} DBFS    RMS {:.1} DBFS", m.peak_db, m.rms_db),
        2,
        PAPER,
    );
    img.text(X + W - 314, 17, "-90", 2, MUTED);
    for i in 0..180 {
        img.rect(X + W - 264 + i, 18, 1, 12, heat(i as f32 * 0.5 - 90.));
    }
    img.text(X + W - 70, 17, "0 DBFS", 2, MUTED);
    let x = |time: f32| X + ((time / scene.duration * (W - 1) as f32).round() as usize).min(W - 1);
    waveform(&mut img, mix, mix.samples.len(), 0);
    spectrum(&mut img, &mix.samples);
    time_axis(&mut img, scene.duration, Y + H);
    for &t in times {
        let col = x(t);
        img.rect(col.saturating_sub(1), Y - 11, 3, 7, MINT);
    }
    if let Some(&t) = scene
        .marks
        .get("hit")
        .filter(|&&t| (0.0..=scene.duration).contains(&t))
    {
        img.text(X + 436, 17, &format!("HIT {t:.3} S"), 2, GOLD);
        let col = x(t);
        img.rect(col, 43, 1, 156, GOLD);
        img.rect(col - 3, 42, 7, 4, GOLD);
        for y in (Y..Y + H).step_by(8) {
            img.rect(col, y, 1, 4, GOLD);
        }
    }
    img.save(path)
}

#[test]
fn fft_recovers_antiphase_tone_and_silence() {
    let mut fft = Spectrum::new(2048);
    let tone: Vec<_> = (0..2048)
        .map(|i| {
            let v = (TAU * i as f32 * 40. / 2048.).sin() * 0.5;
            [v, -v]
        })
        .collect();
    let p = fft.at(&tone, 1024);
    assert!((p[40] - 0.25).abs() < 0.00001);
    assert!(p[1] < 1e-8 && p[60] < 1e-8);
    assert!(fft.at(&[], 0).iter().all(|&v| v == 0.));
}
