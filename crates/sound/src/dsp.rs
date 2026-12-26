//! Per-cue processing and master dynamics.
use crate::{Cue, Curve, Frame, RATE, frames, level};
use std::f64::consts::{SQRT_2, TAU};

fn gain(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}

enum Filter {
    Lowpass,
    Highpass,
    Bell(f32),
    Shelf(f32, bool),
}

// Bilinear second-order filters. Use double precision for the feedback path,
// especially at the bottom of the high-pass range.
fn filter(audio: &mut [Frame], hz: f32, shape: Filter) {
    let (s, c) = (TAU * f64::from(hz / RATE)).sin_cos();
    let alpha = s / SQRT_2;
    let [b0, b1, b2, a0, a1, a2] = match shape {
        Filter::Lowpass => [
            (1.0 - c) * 0.5,
            1.0 - c,
            (1.0 - c) * 0.5,
            1.0 + alpha,
            -2.0 * c,
            1.0 - alpha,
        ],
        Filter::Highpass => [
            (1.0 + c) * 0.5,
            -1.0 - c,
            (1.0 + c) * 0.5,
            1.0 + alpha,
            -2.0 * c,
            1.0 - alpha,
        ],
        Filter::Bell(db) => {
            let a = f64::from(gain(db * 0.5));
            let q = s * 0.5;
            [
                1.0 + q * a,
                -2.0 * c,
                1.0 - q * a,
                1.0 + q / a,
                -2.0 * c,
                1.0 - q / a,
            ]
        }
        Filter::Shelf(db, high) => {
            let a = f64::from(gain(db * 0.5));
            let sign = if high { 1.0 } else { -1.0 };
            let x = a + 1.0;
            let y = a - 1.0;
            let k = 2.0 * a.sqrt() * alpha;
            let u = x + sign * y * c;
            let v = x - sign * y * c;
            [
                a * (u + k),
                -2.0 * a * (x * c + sign * y),
                a * (u - k),
                v + k,
                2.0 * (sign * y - x * c),
                v - k,
            ]
        }
    };
    let (b0, b1, b2, a1, a2) = (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0);
    let mut z = [[0.0; 2]; 2];
    for frame in audio {
        for (x, state) in frame.iter_mut().zip(&mut z) {
            let input = f64::from(*x);
            let y = input * b0 + state[0];
            state[0] = input * b1 - y * a1 + state[1];
            state[1] = input * b2 - y * a2;
            *x = y as f32;
        }
    }
}

fn dynamics(audio: &mut [Frame], cue: &Cue) {
    if cue.drive > 0.0 {
        let drive = gain(24.0 * cue.drive);
        let mut last = [[0.0, 1.0]; 2];
        // Integrate a smooth saturator over each sample interval. Factoring
        // the difference of squares avoids cancellation at almost equal inputs.
        for frame in &mut *audio {
            for (x, prev) in frame.iter_mut().zip(&mut last) {
                let v = drive * *x;
                let root = (1.0 + v * v).sqrt();
                let sat = (v + prev[0]) / (root + prev[1]);
                *x += (sat - *x) * cue.drive;
                *prev = [v, root];
            }
        }
    }
    if cue.ratio > 1.0 {
        let threshold = gain(cue.threshold_db);
        let attack = 1.0 - (-1.0 / (0.002 * RATE)).exp();
        let release = 1.0 - (-1.0 / (0.080 * RATE)).exp();
        let mut env = 0.0;
        for frame in audio {
            let input = level(*frame);
            env += (input - env) * if input > env { attack } else { release };
            if env > threshold {
                let reduction = (threshold / env).powf(1.0 - 1.0 / cue.ratio);
                frame[0] *= reduction;
                frame[1] *= reduction;
            }
        }
    }
}

fn delay(audio: &mut [Frame], cue: &Cue, period: usize) {
    let mut ring = vec![[0.0; 2]; period];
    let mut lp = [0.0; 2];
    for (i, x) in audio.iter_mut().enumerate() {
        let slot = &mut ring[i % period];
        for ch in 0..2 {
            lp[ch] += (slot[ch] - lp[ch]) * 0.53;
        }
        let [l, r] = *x;
        *slot = [
            0.81 * l + 0.19 * r + cue.feedback * lp[1],
            0.46 * r + cue.feedback * lp[0],
        ];
        x[0] += cue.echo * lp[0];
        x[1] += cue.echo * lp[1];
    }
}

// Normalized Walsh-Hadamard scattering preserves energy while distributing
// each return over every delay line. The lines have independent decay gains.
fn scatter(v: &mut [f32; 8]) {
    for half in [1, 2, 4] {
        for block in v.chunks_exact_mut(2 * half) {
            for i in 0..half {
                let (a, b) = (block[i], block[i + half]);
                block[i] = a + b;
                block[i + half] = a - b;
            }
        }
    }
    for x in v {
        *x *= 0.353_553_38;
    }
}

fn room(audio: &mut [Frame], cue: &Cue) {
    let lengths = [1301, 1451, 1601, 1753, 1987, 2237, 2447, 2671];
    let mut lines = lengths.map(|n| vec![0.0; n]);
    let gains = lengths.map(|n| 0.001f32.powf(n as f32 / (RATE * cue.decay)));
    let mut cursor = [0; 8];
    let mut damp = [0.0; 8];
    let mut early = vec![[0.0; 2]; 1024];
    for (i, x) in audio.iter_mut().enumerate() {
        let [l, r] = *x;
        early[i & 1023] = *x;
        let tap = |n: usize| early[(i + 1024 - n) & 1023];
        let l_ref = 0.31 * tap(313)[0] - 0.23 * tap(667)[1] + 0.16 * tap(977)[0];
        let r_ref = 0.29 * tap(433)[1] - 0.24 * tap(587)[0] + 0.17 * tap(869)[1];
        for j in 0..8 {
            let y = lines[j][cursor[j]];
            damp[j] += (y - damp[j]) * 0.48;
        }
        let mut returns = damp;
        let [a, b, c, d, e, f, g, h] = returns;
        x[0] += cue.reverb * (l_ref + 0.34 * (a - b + c - d + e - f + g - h));
        x[1] += cue.reverb * (r_ref + 0.34 * (a + b - c - d - e - f + g + h));
        scatter(&mut returns);
        let p = l + l_ref;
        let q = r + r_ref;
        let send = [p, q, -p, q, -q, p, q, p];
        for j in 0..8 {
            lines[j][cursor[j]] = returns[j] * gains[j] + 0.32 * send[j];
            cursor[j] += 1;
            if cursor[j] == lengths[j] {
                cursor[j] = 0;
            }
        }
    }
}

fn taper(i: usize, n: usize) -> f32 {
    if i >= n {
        return 1.0;
    }
    let x = i as f32 / n as f32;
    x * x * (3.0 - 2.0 * x)
}

// Each cursor only moves forward. Even very dense automation costs one pass
// over the samples plus one pass over the keys, with no envelope allocations.
fn cursor(curve: &Option<Curve>, base: f32) -> impl FnMut(f32) -> f32 + '_ {
    let mut keys = curve.as_ref().map_or(&[][..], |c| c.keys.as_slice());
    let smooth = curve.as_ref().is_some_and(|c| c.smooth);
    move |t| {
        while keys.len() > 1 && t >= keys[1].0 {
            keys = &keys[1..];
        }
        let Some(&(ta, a)) = keys.first() else {
            return base;
        };
        if keys.len() == 1 || t <= ta {
            return a;
        }
        let (tb, b) = keys[1];
        let mut u = (t - ta) / (tb - ta);
        if smooth {
            u = u * u * (3.0 - 2.0 * u);
        }
        // Guard the square roots in the panner against rounding at hard pans.
        (a + (b - a) * u).clamp(a.min(b), a.max(b))
    }
}

fn stereo(pan: f32, width: f32) -> impl Fn(&mut Frame, f32) {
    let left = (1.0 - pan).sqrt();
    let right = (1.0 + pan).sqrt();
    let side_gain = left.min(right) * width;
    move |x, g| {
        if width == 1.0 && pan == 0.0 {
            x[0] *= g;
            x[1] *= g;
        } else {
            let mid = 0.5 * (x[0] + x[1]);
            let side = 0.5 * (x[0] - x[1]) * side_gain;
            *x = [g * (mid * left + side), g * (mid * right - side)];
        }
    }
}

/// Returns whether the timeline cut through a requested effects tail.
pub(super) fn process(audio: &mut Vec<Frame>, cue: &Cue, available: usize, dry_len: usize) -> bool {
    if audio.is_empty() {
        return false;
    }
    if let Some(freq) = cue.highpass_hz {
        filter(audio, freq, Filter::Highpass);
    }
    if let Some(freq) = cue.lowpass_hz {
        filter(audio, freq, Filter::Lowpass);
    }
    if cue.bass_db != 0.0 {
        filter(audio, 180.0, Filter::Shelf(cue.bass_db, false));
    }
    if cue.mid_db != 0.0 {
        filter(audio, cue.mid_hz, Filter::Bell(cue.mid_db));
    }
    if cue.treble_db != 0.0 {
        filter(audio, 4500.0, Filter::Shelf(cue.treble_db, true));
    }
    dynamics(audio, cue);

    let dry = audio.len();
    let attack = frames(cue.fade_in).max(16.min(dry_len / 3));
    let release = frames(cue.fade_out).max(120.min(dry_len / 3));
    for (i, frame) in audio.iter_mut().enumerate() {
        let envelope = taper(i, attack) * taper(dry_len - 1 - i, release);
        frame[0] *= envelope;
        frame[1] *= envelope;
    }

    let mut tail = 0;
    let period = frames(cue.echo_ms * 0.001);
    if cue.echo > 0.0 {
        let repeats = if cue.feedback == 0.0 {
            1
        } else {
            (-9.21 / cue.feedback.ln()).ceil() as usize
        };
        let echo_tail = repeats * period + 48;
        audio.resize((dry + echo_tail).min(available), [0.0; 2]);
        delay(audio, cue, period);
        tail += echo_tail;
    }
    if cue.reverb > 0.0 {
        tail += frames(1.25 * cue.decay + 0.06);
        audio.resize((dry + tail).min(available), [0.0; 2]);
        room(audio, cue);
    }
    let length = audio.len();
    let post_fade = if tail > 0 || dry_len > available {
        120.min(length / 3)
    } else {
        0
    };
    let mut db = cursor(&cue.gain_db_curve, cue.gain_db);
    let mut pan = cursor(&cue.pan_curve, cue.pan);
    let mut width = cursor(&cue.width_curve, cue.width);
    let moving =
        cue.gain_db_curve.is_some() || cue.pan_curve.is_some() || cue.width_curve.is_some();
    let (motion, fixed) = audio.split_at_mut(if moving { dry } else { 0 });
    if moving {
        let base_gain = gain(cue.gain_db);
        for (i, x) in motion.iter_mut().enumerate() {
            // Use the full dry playback clock even if the timeline cuts it short.
            let t = i as f32 / dry_len as f32;
            let g = if cue.gain_db_curve.is_some() {
                gain(db(t))
            } else {
                base_gain
            };
            stereo(pan(t), width(t))(x, g * taper(length - 1 - i, post_fade));
        }
    }
    // Scalar cues and the wet tail both use fixed coefficients.
    let g = gain(db(1.0));
    let apply = stereo(pan(1.0), width(1.0));
    for (i, x) in fixed.iter_mut().rev().enumerate() {
        apply(x, g * taper(i, post_fade));
    }
    dry + tail > available
}

// Offline look-ahead: backward scan anticipates peaks, forward scan releases
// more slowly. A shared gain preserves stereo positions without latency.
pub(super) fn limit(audio: &mut [Frame], peak: f32) -> usize {
    const CEILING: f32 = 0.97;
    if peak <= CEILING {
        return 0;
    }
    let mut env = Vec::with_capacity(audio.len());
    let mut g: f32 = 1.0;
    for &x in audio.iter().rev() {
        let target = CEILING / level(x).max(CEILING);
        g = (g + 1.0 / (RATE * 0.003)).min(target);
        env.push(g);
    }
    let mut limited = 0;
    let release = 1.0 - (-1.0 / (RATE * 0.065)).exp();
    g = 1.0;
    for (x, target) in audio.iter_mut().zip(env.into_iter().rev()) {
        g = (g + (1.0 - g) * release).min(target);
        if g > 0.9998 && target == 1.0 {
            g = 1.0;
        }
        if g < 1.0 {
            limited += 1;
            x[0] *= g;
            x[1] *= g;
        }
    }
    limited
}
