//! Procedural events on a source-time clock. Stochastic excitation is local
//! to each cue, so moving or soloing a sound never changes its texture.
use crate::{Cue, Frame, RATE};
use std::f32::consts::{PI, TAU};

struct Random(u64);

impl Random {
    fn word(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }

    fn unit(&mut self) -> f32 {
        (self.word() >> 40) as f32 / 16777216.0
    }

    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

fn smooth(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// Stateful smooth random control signal with a random interval per gust.
struct Drift {
    from: f32,
    to: f32,
    phase: f32,
    step: f32,
    rate: f32,
}

impl Drift {
    fn new(rate: f32, rng: &mut Random) -> Self {
        Self {
            from: rng.unit(),
            to: rng.unit(),
            phase: 0.0,
            step: rate,
            rate,
        }
    }

    fn next(&mut self, rng: &mut Random) -> f32 {
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.from = self.to;
            self.to = rng.unit();
            self.step = self.rate * rng.between(0.7, 1.6);
        }
        self.from + (self.to - self.from) * smooth(self.phase)
    }
}

// Topology-preserving state variable bandpass. Normalize for unit RMS from
// uniform excitation, so moving the center frequency doesn't move the gain.
#[derive(Default)]
struct Band {
    g: f32,
    a: f32,
    norm: f32,
    mid: [f32; 2],
    side: [f32; 2],
}

impl Band {
    fn new(hz: f32, q: f32) -> Self {
        let mut band = Self::default();
        band.tune(hz, q);
        band
    }

    fn tune(&mut self, hz: f32, q: f32) {
        let g = (PI / RATE * hz.clamp(20.0, 18000.0)).tan();
        self.g = g;
        self.a = 1.0 / (1.0 + g * (g + 1.0 / q));
        self.norm = (3.0 / (q * g * self.a)).sqrt();
    }

    fn tick(&mut self, rng: &mut Random, width: f32) -> Frame {
        let mut excite = |state: &mut [f32; 2]| {
            let y = self.a * (state[0] + self.g * (rng.between(-1.0, 1.0) - state[1]));
            state[0] = 2.0 * y - state[0];
            state[1] += 2.0 * self.g * y;
            y * self.norm
        };
        let m = excite(&mut self.mid);
        let s = excite(&mut self.side) * width;
        [m + s, m - s]
    }
}

fn add(frame: &mut Frame, x: Frame, amount: f32, pan: f32) {
    frame[0] += x[0] * amount * (1.0 - pan).sqrt();
    frame[1] += x[1] * amount * (1.0 + pan).sqrt();
}

#[derive(Default)]
struct Osc(f32);

impl Osc {
    fn next(&mut self, hz: f32) -> f32 {
        self.0 += hz.min(20000.0) / RATE;
        self.0 -= self.0.floor();
        (self.0 * TAU).sin() * (1.0 - smooth((hz - 15000.0) / 7000.0))
    }
}

struct Sound {
    audio: Vec<Frame>,
    rng: Random,
    pitch: f32,
    // Output frames per source second. Synth speed controls the event clock,
    // while oscillator phase and band centers depend on pitch alone.
    clock: f32,
    duration: f32,
    length: usize,
}

impl Sound {
    /// Add a freely decaying resonant mode. The complex rotation includes
    /// amplitude damping, avoiding per-sample sine and exponential calls.
    fn mode(&mut self, at: f32, hz: f32, tau: f32, amplitude: f32, pan: f32) {
        let frequency = hz * self.pitch;
        if frequency >= 21500.0 || at >= self.duration {
            return;
        }
        let start = (at * self.clock).round() as usize;
        let count = (8.0 * tau * self.clock) as usize;
        let decay = (-1.0 / (tau * self.clock)).exp();
        let (s, c) = (TAU * frequency / RATE).sin_cos();
        let (s, c) = (s * decay, c * decay);
        let tilt = 1.0 - smooth((frequency - 16000.0) / 5500.0);
        let (mut x, mut y) = (amplitude * tilt, 0.0);
        for frame in self.audio.iter_mut().skip(start).take(count) {
            (x, y) = (x * c - y * s, x * s + y * c);
            add(frame, [y; 2], 1.0, pan);
        }
    }

    /// Excite a damped noisy resonance. Each transient uses a private random
    /// stream so truncating one tail does not shift later events.
    fn burst(&mut self, at: f32, hz: f32, q: f32, tau: f32, amp: f32, pan: f32) {
        let mut rng = Random(self.rng.word());
        let start = (at * self.clock).round() as usize;
        let count = (7.0 * tau * self.clock) as usize;
        let mut band = Band::new(hz * self.pitch, q);
        let mut gain = amp * (18000.0 / (hz * self.pitch)).min(1.0);
        let decay = (-1.0 / (tau * self.clock)).exp();
        for (i, frame) in self.audio.iter_mut().skip(start).take(count).enumerate() {
            let noise = band.tick(&mut rng, 0.32);
            add(frame, noise, gain * smooth(i as f32 / 8.0), pan);
            gain *= decay;
        }
    }

    fn impact(&mut self) {
        let k = self.rng.between(0.91, 1.09);
        let mut fundamental = Osc::default();
        let mut shell = Osc::default();
        for (i, x) in self
            .audio
            .iter_mut()
            .take((1.3 * self.clock) as usize)
            .enumerate()
        {
            let t = i as f32 / self.clock;
            let drop = (-t * 47.0).exp();
            let f = self.pitch * k;
            let bass = fundamental.next((43.0 + 108.0 * drop) * f);
            let body = shell.next((91.0 + 215.0 * drop * drop) * f);
            let thump = 0.42 * bass * (-t * 9.0).exp() + 0.21 * body * (-t * 26.0).exp();
            add(x, [thump; 2], 1.0, 0.0);
        }
        self.mode(0.0003, 229.0 * k, 0.034, 0.16, -0.08);
        self.mode(0.0006, 367.0 * k, 0.014, 0.10, 0.09);
        self.burst(0.0, 2090.0, 0.55, 0.009, 0.139, 0.0);
        self.burst(0.001, 552.0, 0.94, 0.029, 0.096, -0.08);
        self.burst(0.004, 95.0, 1.3, 0.121, 0.094, 0.04);
        self.burst(0.008, 3500.0, 0.7, 0.021, 0.026, 0.34);
        for i in 0..6 {
            let at = self.rng.between(0.006, 0.045);
            let pan = self.rng.between(-0.64, 0.64);
            let freq = self.rng.between(480.0, 2300.0);
            self.burst(at, freq, 1.9, 0.006, 0.043 / (1.0 + i as f32 * 0.4), pan);
        }
    }

    fn crack(&mut self, power: f32) {
        let k = self.rng.between(0.86, 1.12);
        self.burst(0.0, 3900.0, 0.55, 0.005, 0.27 * power, 0.0);
        self.burst(0.0007, 1090.0, 1.45, 0.012, 0.16 * power, 0.05);
        self.mode(0.0003, 620.0 * k, 0.008, 0.19 * power, 0.12);
        self.mode(0.001, 265.0 * k, 0.015, 0.24 * power, -0.11);
        self.burst(0.004, 390.0, 1.05, 0.030, 0.085 * power, 0.0);
        for _ in 0..14 {
            let at = 0.0015 + self.rng.unit().powi(2) * 0.070;
            let f = self.rng.between(1400.0, 7600.0);
            let pan = self.rng.between(-0.79, 0.79);
            let g = self.rng.between(0.030, 0.125) * power * (-at * 38.0).exp();
            self.burst(at, f, 1.4, 0.002, g, pan);
            self.mode(at, f * 0.52, 0.0023, g, pan);
        }
    }

    fn metal(&mut self) {
        self.burst(0.0, 3050.0, 0.64, 0.012, 0.142, 0.0);
        self.burst(0.002, 555.0, 1.75, 0.042, 0.073, -0.18);
        self.burst(0.003, 7420.0, 0.81, 0.055, 0.035, 0.23);
        let scale = self.rng.between(0.81, 1.19);
        for (hz, tau, a) in [
            (227.0, 0.18, 0.083),
            (473.0, 0.37, 0.106),
            (741.0, 0.48, 0.126),
            (1139.0, 0.22, 0.083),
            (1685.0, 0.41, 0.078),
            (2386.0, 0.32, 0.093),
            (3519.0, 0.27, 0.076),
            (4837.0, 0.13, 0.064),
            (5581.0, 0.16, 0.042),
            (7831.0, 0.08, 0.033),
            (9739.0, 0.09, 0.026),
        ] {
            let f = hz * scale * self.rng.between(0.96, 1.04);
            let offset = self.rng.between(0.0000, 0.0009);
            let pan = self.rng.between(-0.55, 0.55);
            let beat = self.rng.between(2.5, 9.0);
            self.mode(offset, f, tau, a, pan);
            self.mode(offset + 0.0013, f + beat, tau * 0.7, a * 0.59, -pan);
        }
    }

    fn fragments(&mut self, glass: bool) {
        if glass {
            self.burst(0.0, 5300.0, 0.67, 0.021, 0.21, 0.03);
            self.burst(0.0, 1350.0, 1.3, 0.036, 0.105, -0.12);
            self.burst(0.005, 8650.0, 1.17, 0.091, 0.054, 0.24);
        } else {
            self.burst(0.0, 277.0, 1.0, 0.072, 0.124, 0.0);
            self.burst(0.0, 1820.0, 0.8, 0.094, 0.055, -0.16);
        }
        // Repeated collisions of each piece keep the same resonances. A
        // restitution coefficient shortens subsequent flights and impacts.
        let pieces = if glass { 36 } else { 21 };
        let span = self.duration.min(2.0);
        for _ in 0..pieces {
            let size = self.rng.unit();
            let f = if glass {
                1850.0 + size * 5250.0
            } else {
                138.0 + size * size * 990.0
            };
            let mut at = span * self.rng.unit().powi(2) * 0.72;
            let mut flight = self.rng.between(0.031, 0.20) * span;
            let mut energy = self.rng.between(0.052, 0.150) * (1.0 - 0.69 * at / span);
            let pan = self.rng.between(-0.80, 0.80);
            let restitution = self.rng.between(0.46, 0.78);
            let damping = self.rng.between(0.64, 1.36);
            for b in 0..4 {
                if at >= span * 0.92 || energy < 0.008 {
                    break;
                }
                let pos = pan * (0.79 + 0.13 * b as f32);
                if glass {
                    self.burst(at, 5100.0, 0.63, 0.006, energy * 0.55, pos);
                    self.mode(at, f, 0.034 * damping, energy, pos);
                    self.mode(at + 0.0001, f * 1.683, 0.017 * damping, energy * 0.71, pos);
                    self.mode(at, f * 2.84, 0.011, energy * 0.44, pos);
                } else {
                    self.burst(at, f * 1.9, 1.54, 0.010 * damping, energy * 0.87, pos);
                    self.burst(at, f * 5.1, 0.8, 0.004, energy * 0.69, pos);
                    self.mode(at, f, 0.014 * damping, energy * 1.2, pos);
                    self.mode(at, f * 1.45, 0.005, energy, pos);
                    // Loose grit skitters between the larger collisions.
                    self.burst(
                        at + 0.003,
                        1430.0,
                        0.85,
                        0.036 * damping,
                        energy * 0.22,
                        pos,
                    );
                    for _ in 0..3 {
                        let offset = self.rng.between(0.002, 0.035);
                        let grit = self.rng.between(2500.0, 6100.0);
                        self.burst(at + offset, grit, 1.38, 0.003, energy * 0.34, pos);
                    }
                }
                at += flight;
                flight *= restitution;
                energy *= restitution * 0.85;
            }
        }
    }

    fn whoosh(&mut self) {
        let mut rush = Band::default();
        let mut whistle = Band::default();
        let mut air = Band::default();
        let mut bass = Band::default();
        let mut drift = Drift::new(22.0 / self.clock, &mut self.rng);
        let size = self.rng.between(0.82, 1.18) * self.pitch;
        let direction = if self.rng.unit() > 0.5 { 1.0 } else { -1.0 };
        let mut tone = Osc::default();
        for (i, x) in self.audio.iter_mut().enumerate() {
            let u = i as f32 / self.length as f32;
            let pass = (u - 0.60) * 6.2;
            let distance = 1.0 / (1.0 + pass * pass).sqrt();
            let velocity = pass * distance;
            let rough = drift.next(&mut self.rng);
            let doppler = (1.0 - velocity * 0.43) * size;
            let envelope = smooth(u * 3.3) * smooth((1.0 - u) * 3.9) * distance.powi(2);
            let pan = velocity * 0.68 * direction;
            if i % 16 == 0 {
                rush.tune((196.0 + 152.0 * rough) * doppler, 0.84);
                whistle.tune((410.0 + 530.0 * distance + 45.0 * rough) * doppler, 4.6);
                air.tune((1580.0 + 2350.0 * distance) * doppler, 0.67);
                bass.tune(88.0 * doppler, 1.9);
            }
            let whine = tone.next((168.0 + distance * 96.0) * doppler);
            add(
                x,
                rush.tick(&mut self.rng, 0.48),
                0.143 * envelope,
                pan * 0.72,
            );
            add(
                x,
                air.tick(&mut self.rng, 0.79),
                0.068 * envelope * distance,
                pan,
            );
            add(
                x,
                bass.tick(&mut self.rng, 0.15),
                0.107 * envelope,
                pan * 0.36,
            );
            add(x, whistle.tick(&mut self.rng, 0.32), 0.064 * envelope, pan);
            add(x, [whine; 2], 0.085 * envelope, pan * 0.62);
        }
    }

    fn atmosphere(&mut self, kind: &str) {
        let fire = kind == "fire";
        let wind = kind == "wind";
        let events = Random(self.rng.word());
        let mut gust = Drift::new(if fire { 7.2 } else { 1.32 } / self.clock, &mut self.rng);
        let mut breath = Drift::new(3.6 / self.clock, &mut self.rng);
        let mut texture = Drift::new(23.0 / self.clock, &mut self.rng);
        let mut low = Band::default();
        let mut mid = Band::default();
        let mut top = Band::default();
        let mut air = Band::default();
        // The broad low-frequency component stays close to center. Higher
        // bands spread as the moving air becomes more turbulent.
        for (i, x) in self.audio.iter_mut().enumerate() {
            let t = i as f32 / self.clock;
            let g = gust.next(&mut self.rng);
            let b = breath.next(&mut self.rng);
            let noise = texture.next(&mut self.rng);
            let f = self.pitch;
            let pan = (b - 0.5) * 0.42;
            let amp = (0.39 + 0.77 * g) * (0.78 + 0.35 * noise);
            let entry = smooth(t / (0.065f32.min(0.15 * self.duration)));
            let exit = smooth((self.duration - t) / (0.110f32.min(0.24 * self.duration)));
            let envelope = amp * entry * exit;
            let (sub, body, hiss, high) = if wind {
                if i % 32 == 0 {
                    low.tune((75.0 + 55.0 * g) * f, 0.93);
                    mid.tune((167.0 + 114.0 * b) * f, 1.28);
                    top.tune((331.0 + 183.0 * g + 13.0 * b) * f, 19.5);
                    air.tune((1420.0 + 1200.0 * b) * f, 0.84);
                }
                (0.083, 0.063, 0.027 + 0.043 * g, 0.036)
            } else if fire {
                if i % 32 == 0 {
                    low.tune((102.0 + 71.0 * g) * f, 1.13);
                    mid.tune((249.0 + 178.0 * noise) * f, 1.27);
                    top.tune((880.0 + 870.0 * b) * f, 0.89);
                    air.tune((4730.0 + 1250.0 * g) * f, 0.61);
                }
                (0.060, 0.045, 0.029, 0.021)
            } else {
                if i % 32 == 0 {
                    low.tune((41.0 + 13.0 * g) * f, 2.25);
                    mid.tune((81.0 + 24.0 * b) * f, 1.75);
                    top.tune((132.0 + 75.0 * g) * f, 1.03);
                    air.tune((244.0 + 176.0 * noise) * f, 1.07);
                }
                (0.143, 0.097, 0.054, 0.012)
            };
            add(x, low.tick(&mut self.rng, 0.12), sub * envelope, 0.0);
            add(
                x,
                mid.tick(&mut self.rng, 0.48),
                body * envelope,
                -pan * 0.55,
            );
            add(x, top.tick(&mut self.rng, 0.66), hiss * envelope, pan);
            add(x, air.tick(&mut self.rng, 0.82), high * envelope, pan * 1.5);
        }
        self.rng = events;
        let span = (self.audio.len() as f32 / self.clock).min(self.duration);
        if fire {
            let mut at = 0.008;
            while at < span {
                let pan = self.rng.between(-0.86, 0.86);
                let mass = self.rng.unit();
                let amp = 0.017 + 0.146 * mass.powi(3);
                let f = self.rng.between(1620.0, 6320.0);
                self.burst(at, f, 1.2, 0.0025 + mass * 0.003, amp, pan);
                self.mode(at, f * 0.27, 0.003, amp * 1.4, pan);
                self.burst(at + 0.002, 255.0, 1.45, 0.015, amp * 0.5, pan);
                if mass > 0.73 {
                    self.burst(at + 0.013, f * 0.8, 1.04, 0.002, amp * 0.51, pan);
                    self.burst(at + 0.005, 6830.0, 0.61, 0.040, amp * 0.12, pan);
                }
                at += self.rng.between(0.001, 0.047);
            }
        } else if !wind {
            let mut at = 0.032;
            while at < span {
                let f = self.rng.between(52.0, 118.0);
                let pan = self.rng.between(-0.42, 0.42);
                let energy = self.rng.between(0.066, 0.186);
                self.mode(at, f, 0.077, energy, pan);
                self.burst(at + 0.011, 1.29 * f, 1.1, 0.127, energy * 0.74, -pan);
                at += self.rng.between(0.092, 0.413);
            }
            // Bury this layer below wind and upper-frequency material sounds.
            let coefficient = 1.0 - (-TAU * 258.0 * self.pitch / RATE).exp();
            let mut state = [0.0; 2];
            for frame in &mut self.audio {
                for ch in 0..2 {
                    state[ch] += coefficient * (frame[ch] - state[ch]);
                }
                *frame = state;
            }
        }
    }

    fn thunder(&mut self) {
        self.crack(0.74);
        self.burst(0.004, 115.0, 0.92, 0.170, 0.21, 0.0);
        self.burst(0.023, 376.0, 1.1, 0.112, 0.082, 0.12);
        self.burst(0.029, 53.0, 1.47, 0.43, 0.142, -0.06);
        // Secondary discharges spread over time and space. Distant arrivals
        // have lost much of their high frequency energy.
        let total = self.duration.min(5.0);
        for i in 0..21 {
            let u = (i as f32 + self.rng.unit()) / 21.0;
            let at = 0.021 + u * u * total * 0.78;
            let pan = self.rng.between(-0.71, 0.71);
            let f = self.rng.between(125.0, 316.0) * (1.0 - 0.6 * u);
            let power = self.rng.between(0.053, 0.118) * (1.0 - u * 0.86);
            self.burst(at, f, 1.28, 0.079 + u * 0.18, power, pan);
            self.burst(
                at + 0.014,
                f * 0.43,
                1.65,
                0.23 + u * 0.17,
                power * 0.85,
                -pan * 0.44,
            );
            self.burst(at, f * 5.0, 0.87, 0.034, power * 0.29 * (1.0 - u), pan);
        }
    }

    fn electric(&mut self, charge: bool) {
        let mut osc = Osc::default();
        let mut carrier = Osc::default();
        let mut bass = Osc::default();
        let mut pulse = Osc::default();
        let mut arc = Band::default();
        let mut buzz = Band::default();
        let mut jitter = Drift::new(225.0 / self.clock, &mut self.rng);
        let k = self.rng.between(0.92, 1.08) * self.pitch;
        let sparks = Random(self.rng.word());
        for (i, x) in self.audio.iter_mut().enumerate() {
            let u = i as f32 / self.length as f32;
            let t = i as f32 / self.clock;
            let j = jitter.next(&mut self.rng);
            let (f, env, flutter) = if charge {
                let rise = u * u;
                let pulse_rate = (4.8 + rise * 28.0) * RATE / self.clock;
                let gate = pulse.next(pulse_rate);
                let env = smooth(u * 6.0) * (0.20 + rise) * smooth((1.0 - u) * 12.0);
                (k * (144.0 + 899.0 * rise), env, 0.79 + 0.21 * gate)
            } else {
                if t > 1.2 {
                    break;
                }
                let drop = (-t * 21.0).exp();
                let gate = pulse.next((79.0 + 162.0 * drop) * k);
                let env = (-t * 10.6).exp() * (0.53 + 0.57 * j);
                (k * (148.0 + 2190.0 * drop), env, 0.65 + 0.35 * gate)
            };
            if i % 12 == 0 {
                arc.tune(2.81 * f + 1160.0 * k, 0.93);
                buzz.tune(f * 1.37, 4.25);
            }
            let env = flutter * env;
            let modulator = osc.next(f * 1.712);
            let index = if charge { 0.21 + 0.17 * u } else { 0.77 };
            let y = carrier.next(f * (1.0 + index * modulator + (j - 0.5) * 0.077));
            let sub = bass.next(0.275 * f * (1.0 + 0.03 * j));
            add(x, [y; 2], env * 0.29, 0.0);
            add(x, [sub; 2], env * 0.17, 0.06);
            add(x, arc.tick(&mut self.rng, 0.68), env * 0.084, 0.10);
            add(x, buzz.tick(&mut self.rng, 0.45), env * 0.081, -0.08);
        }
        if !charge {
            self.rng = sparks;
            self.burst(0.0, 6240.0, 0.7, 0.012, 0.14, 0.0);
            self.burst(0.004, 605.0, 1.29, 0.028, 0.11, -0.14);
            for _ in 0..10 {
                let t = self.rng.between(0.002, 0.137);
                let pan = self.rng.between(-0.92, 0.92);
                let f = self.rng.between(2330.0, 8300.0);
                self.burst(t, f, 1.27, 0.0023, 0.14 * (-t * 11.0).exp(), pan);
            }
        }
    }
}

pub(super) fn generate(cue: &Cue, pitch: f32, count: usize, length: usize) -> Vec<Frame> {
    if count == 0 {
        return Vec::new();
    }
    // Layers sharing a seed should never share their noise excitation across
    // different materials. Derive a stable stream without depending on KINDS order.
    let seed = cue.kind.bytes().fold(cue.seed, |state, byte| {
        state.rotate_left(11) ^ (u64::from(byte) * 0x0100_0000_01b3)
    });
    let mut synth = Sound {
        audio: vec![[0.0; 2]; count],
        rng: Random(seed),
        pitch,
        clock: RATE / cue.speed,
        duration: cue.duration,
        length,
    };
    match cue.kind.as_str() {
        "impact" => synth.impact(),
        "crack" => synth.crack(1.0),
        "metal" => synth.metal(),
        "debris" => synth.fragments(false),
        "glass" => synth.fragments(true),
        "whoosh" => synth.whoosh(),
        "thunder" => synth.thunder(),
        "wind" | "rumble" | "fire" => synth.atmosphere(&cue.kind),
        "charge" => synth.electric(true),
        "zap" => synth.electric(false),
        _ => unreachable!("validated procedural sound kind"),
    }
    for v in synth.audio.iter_mut().flatten() {
        // Transparent through the body, with a differentiable soft knee for
        // coincident stochastic peaks. Avoid normalizing quiet tails upward.
        let over = v.abs() - 0.55;
        if over > 0.0 {
            *v = v.signum() * (0.55 + 0.38 * over / (0.38 * 0.38 + over * over).sqrt());
        }
    }
    synth.audio
}
