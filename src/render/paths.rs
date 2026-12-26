//! Swept surfaces and branching channels. Positions and widths are in stage units.
//! Only the filter for resolving a strand narrower than a pixel is screen-space.
use super::{Brush, Canvas, Kind, PI, Random, TAU, Vec2, Vec3, smooth, vec2};

struct Frame {
    axis: Vec3,
    up: Vec3,
    side: Vec3,
    length: f32,
}

impl Frame {
    fn new(b: &Brush) -> Self {
        let delta = b.to - b.pos;
        let axis = delta.normalize_or_zero();
        let pole = if axis.y.abs() > 0.999 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let side = pole.cross(axis).normalize_or_zero();
        let (s, c) = b.angle.sin_cos();
        let up = axis.cross(side) * c + side * s;
        Self {
            axis,
            up,
            side: up.cross(axis),
            length: delta.length(),
        }
    }

    fn arc(&self, b: &Brush, u: f32) -> Vec3 {
        b.pos.lerp(b.to, u)
            + (self.up * b.l.bend + self.side * b.l.sway) * (4. * b.r * u * (1. - u))
    }
}

#[derive(Clone, Copy)]
struct Sample {
    p: Vec3,
    radius: f32,
    energy: f32,
}

impl Sample {
    fn project(c: &Canvas, p: Vec3, radius: f32, energy: f32) -> Self {
        let p = c.project(p);
        Self {
            p,
            radius: radius * c.ppu(p.z.max(0.1)),
            energy,
        }
    }
}

/// Distribute ~one pixel of coverage between incident segments at a join.
/// Stacking two round caps there would produce bright dots all along the wire.
fn filament(c: &mut Canvas, a: Sample, b: Sample, joints: [Vec2; 2], rgb: Vec3) {
    if a.p.z.min(b.p.z) < 0.1 || a.radius.max(b.radius) <= 0. || a.energy.max(b.energy) <= 0. {
        return;
    }
    let delta = b.p - a.p;
    let length = delta.truncate().length();
    if length < 0.0001 {
        return;
    }
    let inv = length.recip();
    let tangent = delta.truncate() * inv;
    let edge = a.radius.max(b.radius) * 1.4 + 1.;
    let (x0, y0, x1, y1) = c.bounds(
        a.p.min(b.p).truncate() - edge,
        a.p.max(b.p).truncate() + edge,
    );
    if x0 >= x1 {
        return;
    }
    for y in y0..y1 {
        let dy = y as f32 + 0.5 - a.p.y;
        let (mut left, mut right) = (x0, x1);
        if delta.y.abs() > 2. * edge {
            let x = |v: f32| a.p.x + delta.x * (v / delta.y).clamp(0., 1.);
            let (u, v) = (x(dy - edge), x(dy + edge));
            left = left.max((u.min(v) - edge) as usize);
            right = right.min((u.max(v) + edge).ceil() as usize);
        }
        for x in left..right {
            let d = vec2(x as f32 + 0.5 - a.p.x, dy);
            let along = tangent.dot(d);
            let end = (joints[0].dot(d) + 0.5).clamp(0., 1.)
                - (joints[1].dot(d - delta.truncate()) + 0.5).clamp(0., 1.);
            if end <= 0. {
                continue;
            }
            let u = (along * inv).clamp(0., 1.);
            let r = a.radius + (b.radius - a.radius) * u;
            let width = r.max(0.5);
            let across =
                ((width - tangent.perp_dot(d).abs()) / (0.62 * width).max(1.) + 0.5).clamp(0., 1.);
            if across <= 0. {
                continue;
            }
            let alpha = end * across * (2. * r).min(1.) * (a.energy + u * (b.energy - a.energy));
            c.put(y * c.w + x, a.p.z + delta.z * u, rgb, alpha);
        }
    }
}

#[derive(Clone, Copy)]
struct Rib {
    p: Vec3,
    across: Vec3,
    lift: Vec3,
    u: f32,
    taper: f32,
}
impl Rib {
    fn at(self, v: f32) -> Vec3 {
        self.p + self.across * v + self.lift * (1. - v * v)
    }
}

struct Sweep {
    frame: Frame,
    head: f32,
    tail: f32,
    release: f32,
    seed_phase: f32,
}

impl Sweep {
    fn new(b: &Brush) -> Self {
        let rise = (b.t / b.l.sweep).min(1.);
        let release = ((b.t - b.l.sweep) / (1. - b.l.sweep).max(0.00001)).max(0.);
        Self {
            frame: Frame::new(b),
            head: rise * (1.35 - 0.35 * rise),
            tail: release * (0.65 + 0.35 * release),
            release,
            seed_phase: Random(b.l.seed).next() * TAU,
        }
    }

    fn rib(&self, b: &Brush, x: f32) -> Rib {
        let f = &self.frame;
        let u = self.tail + (self.head - self.tail) * x;
        let slash = b.l.kind == Kind::Slash;
        let arc = 4. * u * (1. - u);
        let phase = self.seed_phase;
        let j = b.l.jitter;
        let flow = u * TAU - b.t * 4.;
        // The slash pivots about the source. The back of the fan opens during
        // the wind-up while the advancing edge remains pinned at impact.
        let (mut p, normal) = if slash {
            let h = b.l.bend * b.r;
            let open = smooth(0., 0.42, self.head);
            let arch = (h.abs() * 1.35).min(1.);
            let back = f.length.min(3.75) * arch * open;
            let half = (f.length + back) * 0.5;
            let hook = f.length.min(4.) * arch * 0.165;
            // Keep the back of the cut attached to its source until the lead
            // has crossed overhead. Its release then opens the trailing fan.
            let loose = smooth(0.55, 0.94, self.head);
            let extent =
                |u: f32| 1. - (1. - loose) * (1. - u / self.head.max(0.0001)).clamp(0., 1.).powi(4);
            // Draw the lower part of the blade in towards the hilt before
            // turning out again. This keeps the cut visible beside the target.
            let path = |u: f32| {
                let (s, k) = (PI * u).sin_cos();
                let draw_in = smooth(0.60, 0.88, u) * smooth(1., 0.90, u);
                let run = (1. - arch) * f.length * u + arch * (f.length - half * (1. + k))
                    - hook * draw_in;
                let tip = (1. - u).powi(4) * open;
                let rise = h * (1.53 * s * (1. - 0.84 * smooth(0.69, 1., u)) - 0.42 * tip);
                vec2(run, rise) * extent(u)
            };
            let twist = (u * TAU - 0.6 - 0.55 * b.t).sin();
            let depth = (b.l.sway * b.r + 0.19 * h * twist) * arc * extent(u);
            let xy = path(u);
            let p = b.pos + f.axis * xy.x + f.up * xy.y + f.side * depth;
            let dir = path(u + 0.001) - path(u - 0.001);
            (p, (f.up * dir.x - f.axis * dir.y).normalize_or_zero())
        } else {
            let tangent =
                f.axis * f.length + (f.up * b.l.bend + f.side * b.l.sway) * ((4. - 8. * u) * b.r);
            (f.arc(b, u), tangent.cross(f.side).normalize_or_zero())
        };
        let flutter = (flow * 2.4 + phase).sin() + 0.33 * (flow * 5.3 - phase).sin();
        p += (normal * flutter + f.side * (flow * 3.6 + phase).sin()) * (j * b.r * arc * 0.52);
        if x == 1. && self.head == 1. {
            p = b.to;
        }
        let taper = if slash {
            (x * (1. - x)).sqrt() * (2.45 - 0.86 * x) * smooth(0., 0.15, x).sqrt()
        } else {
            0.62 * x.sqrt() * smooth(1., 0.91, x).sqrt()
        };
        let ripple =
            1. + j * (1.24 * flutter + 0.8 * (flow * 1.6).cos() + 0.38 * (flow * 4.3).sin());
        let ripple = if slash {
            ripple * (1. - 0.42 * smooth(0.78, 0.91, u))
        } else {
            ripple
        };
        let radius = b.width
            * taper
            * ripple.max(0.08)
            * smooth(0., if slash { 0.83 } else { 0.48 }, self.head).sqrt()
            * (1. - 0.68 * self.release);
        let roll = if slash {
            0.32 * (1.5 * flow).sin() + 0.07
        } else {
            0.2 * (flow * 1.2).sin()
        };
        Rib {
            p,
            across: (normal + f.side * roll) * radius,
            lift: f.side * (radius * 0.18),
            u,
            taper,
        }
    }
}

/// Interpolate the radiance over a curved cross section. Narrow bands describe
/// grazing highlights, wider bands the dyed satin between them.
fn satin(c: &mut Canvas, b: &Brush, sweep: &Sweep, ribs: &[Rib], energy: f32) {
    let stops = [
        (-1., 0.52, 0.28),
        (-0.94, 0.68, 0.04),
        (-0.73, 0.8, 0.),
        (-0.48, 0.93, 0.07),
        (-0.34, 1.05, 0.23),
        (-0.18, 1., 0.07),
        (0.15, 0.69, 0.),
        (0.53, 0.49, 0.01),
        (0.69, 0.64, 0.06),
        (0.82, 0.83, 0.015),
        (0.96, 0.65, 0.04),
        (1., 0.59, 0.39),
    ];
    let row = |r: Rib| {
        let phase = r.u * TAU - b.t * 6.;
        let shift = 0.31 * (phase * 1.4).sin() + 0.085 * (phase * 2.8).cos();
        let gleam = 0.54 + 0.43 * (phase * 1.8).sin();
        let strength = (0.62 + 0.38 * r.taper) * (0.83 + 0.14 * (phase * 2.2).sin());
        let fray = smooth(0., 0.6, sweep.release);
        let x = (r.u - sweep.tail) / (sweep.head - sweep.tail);
        stops.map(|(v, tint, gloss)| {
            let grain = (phase * 3.1 + v * 20.).cos();
            let satin = (phase * 1.18 + v * 6.).cos();
            let silk = 0.94 + 0.11 * grain + 0.105 * satin;
            let color = (b.rgb * tint + b.accent * (gloss * gleam)) * (strength * silk);
            // The thin bands cool at different rates as the tail burns back.
            let loss = fray * (0.43 + 0.23 * grain + 0.17 * satin + 0.14 * v);
            let heat = smooth(loss - 0.13, loss + 0.12, x);
            (r.at(v + shift * (1. - v * v)), color, heat)
        })
    };
    let mut a = row(ribs[0]);
    for &r in &ribs[1..] {
        let d = row(r);
        for i in 1..d.len() {
            let [(p, cp, hp), (q, cq, hq), (r, cr, hr), (s, cs, hs)] =
                [a[i - 1], d[i - 1], d[i], a[i]];
            let coverage = hp.max(hq).max(hr).max(hs);
            if coverage > 0. {
                let alpha = energy * coverage;
                let cp = cp * (hp / coverage);
                let cr = cr * (hr / coverage);
                c.tri([p, q, r], [cp, cq * (hq / coverage), cr], alpha);
                c.tri([p, r, s], [cp, cr, cs * (hs / coverage)], alpha);
            }
        }
        a = d;
    }
}

fn threads(c: &mut Canvas, b: &Brush, ribs: &[Rib], energy: f32) {
    let mut rand = Random(b.l.seed);
    let scale = (b.width / 0.42).sqrt();
    let slash = b.l.kind == Kind::Slash;
    for i in 0..b.l.count {
        let offset = match i {
            0 => 1.14,
            1 => -1.06,
            2 => 0.63,
            3 => 0.83,
            4 => -1.24,
            _ => rand.range(-0.58, 1.24),
        };
        let phase = rand.next() * TAU;
        let freq = rand.range(1.1, 2.6);
        let wave = if i < 2 { 0.10 } else { rand.range(0.19, 0.51) };
        let radius = scale
            * match i {
                0 => 0.009,
                1 => 0.0065,
                2 if slash => 0.024,
                _ => rand.range(0.0045, 0.011),
            };
        let color = if i < 2 {
            b.accent * 1.9 + b.rgb * 0.06
        } else {
            b.accent * rand.range(0.8, 1.35)
        };
        trace(
            c,
            color,
            ribs.iter().map(|&r| {
                let t = r.u * TAU * freq + phase - b.t * (3. + freq);
                let v = offset + wave * (t.sin() + b.l.jitter * 2.6 * (t * 2.18).cos());
                let swing = if slash { smooth(0.52, 0.92, r.u) } else { 0. };
                let v = v * (1. + swing * 0.42) + swing * (phase + 2. * t).cos() * 0.36;
                let shine = (0.62 + 0.38 * (t * 1.3).cos()) * (0.9 + 0.1 * (t * 4.1).sin());
                let rad = radius * r.taper.sqrt() * (0.45 + 0.55 * shine);
                (r.at(v), rad, energy * shine)
            }),
        );
        if slash && i < 4 {
            // A narrow secondary reflection crosses the weave as it turns.
            trace(
                c,
                b.accent * 1.6,
                ribs.iter().map(|&r| {
                    let t = 2.1 * TAU * r.u + phase - b.t * 4.;
                    let v = offset * 0.66 + 0.46 * t.sin() + 0.12 * (t * 2.6).sin();
                    let rad = scale * r.taper.sqrt() * (0.005 + 0.002 * (t * 2.3).sin());
                    let gleam = smooth(-0.91, 0.68, (t * 0.83).cos());
                    (r.at(v), rad, energy * gleam)
                }),
            );
        }
    }
}

// A few moving diamond glints pick out the folds near the inner edge.
fn inlay(c: &mut Canvas, b: &Brush, sweep: &Sweep, energy: f32) {
    if b.l.count == 0 {
        return;
    }
    let mut rng = Random(b.l.seed);
    for i in 0..b.l.count.min(12) {
        let u = (0.12 + i as f32 * 0.072 + b.t * 0.31).fract();
        let x = (u - sweep.tail) / (sweep.head - sweep.tail);
        let w = rng.range(0.007, 0.014);
        if !(0.08..0.94).contains(&x) {
            continue;
        }
        let p = sweep.rib(b, x);
        let v = -0.83 + 0.08 * (TAU * u * 2. - b.t * 2.).sin();
        let a = sweep.rib(b, x - w).at(v - 0.04);
        let d = sweep.rib(b, x + w).at(v + 0.04);
        let [q, r] = [p.at(v + 0.09), p.at(v - 0.09)];
        let alpha = energy * smooth(0.08, 0.21, x) * smooth(0.94, 0.66, x);
        c.tri([a, q, r], [b.accent; 3], alpha * 0.71);
        c.tri([d, q, r], [b.accent; 3], alpha * 0.71);
    }
    // Small specular glints escape from the fast outer edge.
    for _ in 0..(b.l.count.min(12) * 3) {
        let u = (rng.next() + 0.19 * b.t).fract();
        let x = (u - sweep.tail) / (sweep.head - sweep.tail);
        let phase = rng.next() * TAU;
        let distance = rng.range(1.1, 1.49);
        let radius = rng.range(0.014, 0.052);
        if !(0.1..0.91).contains(&x) {
            continue;
        }
        let r = sweep.rib(b, x);
        let p = r.at(distance + b.t * 0.26);
        let gleam = smooth(-0.5, 0.63, (b.t * 17. + phase).cos());
        let alpha = energy * gleam * smooth(0.1, 0.26, x) * smooth(0.91, 0.71, x);
        c.dot(p, b.width * radius, b.accent * 1.82, alpha, true);
    }
}

pub(super) fn ribbon(c: &mut Canvas, b: &Brush) {
    if b.width <= 0. || b.power <= 0. {
        return;
    }
    if b.l.kind == Kind::Beam {
        beam(c, b);
        return;
    }
    let sweep = Sweep::new(b);
    let energy = smooth(0., 0.24, sweep.head) * smooth(1., 0.14, sweep.release);
    if energy <= 0. {
        return;
    }
    let n = if b.l.kind == Kind::Slash { 144 } else { 88 };
    let ribs: Vec<_> = (0..=n).map(|i| sweep.rib(b, i as f32 / n as f32)).collect();
    if b.l.kind == Kind::Slash {
        satin(c, b, &sweep, &ribs, energy);
    } else {
        // The highlight can be thinner than a pixel even at full resolution.
        for (scale, color) in [(1., b.rgb * 0.46), (0.6, b.rgb * 0.58), (0.19, b.accent)] {
            trace(
                c,
                color,
                ribs.iter()
                    .map(|r| (r.p, r.across.length() * scale, energy)),
            );
        }
    }
    threads(c, b, &ribs, energy);
    let impact = smooth(0.78, 1., sweep.head) * smooth(0.4, 0., sweep.release);
    let tip = ribs[n].p;
    let near = ribs[n - 13].p;
    b.light(c, tip, 2.9 * b.r, energy * (0.38 + impact * 1.12));
    b.light(c, near, 2.1 * b.r, 0.47 * energy);
    let flash = energy * impact;
    c.dot(
        near,
        b.width * 1.42,
        b.accent * 0.73,
        energy * (0.22 + impact * 0.78),
        true,
    );
    if b.l.kind == Kind::Slash {
        inlay(c, b, &sweep, energy);
        let flare = (b.accent * 0.72 + b.rgb * 0.28) * b.l.spill;
        c.light(near, flare, 2.2 * b.r, flash * 1.05);
        let cut = sweep.frame.axis - sweep.frame.up * 0.32;
        let glow = (b.accent + b.rgb * 0.1) * 1.72;
        for sign in [1., -1.] {
            c.stroke(
                near,
                near + cut * (sign * impact * b.r * 1.52),
                [b.width * 0.085, 0.],
                glow,
                flash,
            );
        }
    }
}

fn trace(c: &mut Canvas, color: Vec3, samples: impl Iterator<Item = (Vec3, f32, f32)>) {
    // Adjacent spans clip against the same bisector. This prevents both
    // pinholes on the outside of a bend and doubling up on the inside.
    let mut samples = samples.peekable();
    let Some((p, r, e)) = samples.next() else {
        return;
    };
    let mut a = Sample::project(c, p, r, e);
    let mut start = None;
    while let Some((p, r, e)) = samples.next() {
        let b = Sample::project(c, p, r, e);
        let dir = (b.p - a.p).truncate().normalize_or_zero();
        let end = if let Some(&(next, _, _)) = samples.peek() {
            let ahead = (c.project(next) - b.p).truncate().normalize_or_zero();
            (dir + ahead).normalize_or_zero()
        } else {
            dir
        };
        filament(c, a, b, [start.unwrap_or(dir), end], color);
        start = Some(end);
        a = b;
    }
}

fn beam(c: &mut Canvas, b: &Brush) {
    let frame = Frame::new(b);
    let energy = b.envelope(0.085, 0.21);
    if energy <= 0. {
        return;
    }
    let head = smooth(0., b.l.sweep, b.t);
    let tail = smooth(0.83, 1., b.t);
    let mut rng = Random(b.l.seed);
    let time = b.seconds * b.l.speed;
    let phase = rng.next() * TAU;
    let width = b.width * energy.sqrt();
    // Give the helix a frame normal to the local direction, including on
    // curved beams. The current running along it is evaluated in seconds.
    let curve: Vec<_> = (0..=96)
        .map(|i| {
            let u = tail + (head - tail) * (i as f32 / 96.);
            let tangent = (frame.axis * frame.length
                + (frame.up * b.l.bend + frame.side * b.l.sway) * ((4. - 8. * u) * b.r))
                .normalize_or_zero();
            let n = tangent.cross(frame.side).normalize_or_zero();
            let side = n.cross(tangent);
            let wave = TAU * (u * 2.4 - time * 2.) + phase;
            let arc = 4. * u * (1. - u);
            let p = frame.arc(b, u)
                + (n * wave.sin() + side * (wave * 1.7).cos()) * (b.l.jitter * b.r * arc * 0.48);
            (p, n, side, u, arc, wave)
        })
        .collect();
    for i in 0..b.l.count {
        let offset = TAU * (i as f32 / b.l.count as f32 + rng.range(-0.12, 0.12));
        let twist = rng.range(0.93, 2.07);
        let spin = rng.range(1.28, 2.);
        let extent = width * b.r * rng.range(1.1, 2.6);
        let rad = width * rng.range(0.037, 0.093);
        let color = b.rgb * 1.45 + b.accent * rng.range(0.16, 0.51);
        trace(
            c,
            color,
            curve.iter().map(|&(p, n, side, u, arc, wave)| {
                let theta = TAU * (u * twist - time * spin) + offset + 0.23 * wave.cos();
                let (s, k) = theta.sin_cos();
                let amp = arc * extent * (0.85 + 0.18 * (wave + offset).cos());
                let gleam = 0.72 + 0.28 * (theta * 1.6).cos();
                (p + (n * s + side * k) * amp, rad * gleam, energy * gleam)
            }),
        );
    }
    for (scale, color) in [
        (1.16, b.rgb * 0.08),
        (0.65, b.rgb * 0.56),
        (0.41, b.rgb * 1.17),
        (0.165, b.accent * 1.35),
    ] {
        trace(
            c,
            color,
            curve.iter().map(|&(p, _, _, _, _, wave)| {
                let pulse = 1. + 0.11 * wave.sin() + 0.055 * (wave * 2.2).cos();
                (p, width * scale * pulse, energy)
            }),
        );
    }
    let tip = curve.last().unwrap().0;
    b.light(c, curve[0].0, 1.9 * b.r, energy * 0.7);
    b.light(
        c,
        tip,
        2.95 * b.r,
        energy * (1.58 + 0.31 * (time * 25.).sin()),
    );
    b.light(c, curve[83].0, 1.42 * b.r, energy * 0.81);
    c.dot(curve[0].0, width * 1.45, b.rgb * 1.85, energy, true);
    c.dot(tip, width * 2.5, b.rgb * 1.22, energy, true);
    c.dot(tip, width * 1.14, b.accent * 1.6, energy, true);
}

/// Midpoint displacement across several octaves. The endpoints are never
/// perturbed. Only the finer detail strikes a new path on each electric pulse.
fn channel<const N: usize>(
    a: Vec3,
    b: Vec3,
    across: Vec3,
    side: Vec3,
    seed: u64,
    phase: f32,
) -> [Vec3; N] {
    let mut line = [a; N];
    line[N - 1] = b;
    let mut step = N - 1;
    let mut scale = 1.;
    let mut fixed = Random(seed);
    let tick = phase as u64;
    let epoch = |i: u64| Random(seed ^ (i + 1).wrapping_mul(0x8bd7e09467f28d3d));
    let mut now = epoch(tick);
    let mut next = epoch(tick + 1);
    let f = smooth(0.52, 1., phase.fract());
    while step >= 2 {
        for i in (0..N - 1).step_by(step) {
            let displacement = |rng: &mut Random| across * rng.signed() + side * rng.signed();
            let d = displacement(&mut now).lerp(displacement(&mut next), f);
            let weight = if step == N - 1 { 0.26 } else { 0.96 };
            let middle = (line[i] + line[i + step]) * 0.5;
            line[i + step / 2] = middle + displacement(&mut fixed).lerp(d, weight) * scale;
        }
        step /= 2;
        scale *= 0.57;
    }
    line
}

fn discharge(c: &mut Canvas, b: &Brush, path: &[Vec3], weight: f32, energy: f32, front: f32) {
    if energy <= 0. || front <= 0. {
        return;
    }
    let ground = b.l.kind == Kind::Cracks;
    let trunk = !ground && weight == 1.;
    let length = (path.len() - 1) as f32;
    let end = length * front.min(1.);
    let count = end.ceil() as usize;
    let width = b.width * weight * if ground { 1.24 } else { 1. };
    let (base, core) = if ground {
        (b.rgb * 1.05, b.accent * 0.52)
    } else {
        (b.rgb * 1.36, b.accent * 1.21)
    };
    for (scale, color) in [(0.74, base), (0.29, core)] {
        let mut light = Random(b.l.seed);
        trace(
            c,
            color,
            (0..=count).map(|i| {
                let u = (i as f32).min(end);
                let v = u / length;
                let p = if i > 0 {
                    path[i - 1].lerp(path[i], u - (i - 1) as f32)
                } else {
                    path[0]
                };
                let taper = if trunk {
                    1.
                } else {
                    (1. - v).sqrt() * (1. - v * 0.34)
                };
                let amp = if ground {
                    light.range(0.48, 1.42)
                } else {
                    light.range(0.76, 1.18)
                };
                let radius = width * scale * taper * amp;
                (p, radius, energy)
            }),
        );
    }
}

fn bolt(c: &mut Canvas, b: &Brush) {
    let frame = Frame::new(b);
    let time = b.seconds * b.l.speed;
    let peak = smooth(0.39, 0.06, b.t);
    let energy = b.envelope(0.039, 0.6) * (0.72 + 0.24 * peak + 0.16 * (time * TAU).cos());
    if energy <= 0. {
        return;
    }
    let front = smooth(0., b.l.sweep, b.t);
    let span = frame.length * b.r;
    let noise = b.l.jitter * span * 1.24;
    let path = channel::<65>(
        b.pos,
        b.to,
        frame.up * noise,
        frame.side * noise,
        b.l.seed,
        time,
    );
    let mut rng = Random(b.l.seed);
    for i in 0..b.l.count {
        let start = 0.14 + 0.68 * (i as f32 + rng.next()) / (b.l.count as f32);
        let idx = (start * 64.) as usize;
        let from = path[idx];
        let phase = i as f32 * PI + rng.range(-1.13, 1.13);
        let lateral = frame.up * phase.cos() + frame.side * phase.sin();
        let reach = rng.range(0.18, 0.41);
        let seed = rng.0;
        let end = if i % 3 == 1 {
            path[((start + reach).min(1.) * 64.) as usize]
        } else {
            from + (frame.axis * rng.range(0.16, 0.9) + lateral) * span * reach
        };
        let size = (end - from).length() * b.l.jitter;
        let normal = lateral.cross(frame.axis);
        let branch = channel::<17>(
            from,
            end,
            (lateral + normal * 0.71) * size * 1.37,
            frame.axis * size * 1.25,
            seed,
            time,
        );
        let flicker = 0.74 + 0.26 * (TAU * time * 0.61 + phase).sin();
        let power = energy * flicker;
        let travel = (front - start) / reach;
        discharge(c, b, &branch, rng.range(0.29, 0.57), power, travel);
        // A hairline leader splits off with its own direction, delay and tip.
        let root = branch[7];
        let tip = root
            + (lateral * 0.29
                + normal * rng.range(-0.4, 0.4)
                + frame.axis * rng.range(-0.61, 0.61))
                * (reach * span);
        let twig = channel::<9>(
            root,
            tip,
            lateral * size * 0.41,
            frame.up * size * 0.58,
            rng.0,
            time,
        );
        discharge(c, b, &twig, 0.21, power * 0.74, 2. * travel - 0.88);
    }
    discharge(c, b, &path, 1., energy, front);
    let seg = (front * 64.).min(63.) as usize;
    let point = path[seg].lerp(path[seg + 1], front * 64. - seg as f32);
    b.light(c, b.pos, b.r * 1.8, energy * 0.51);
    b.light(c, point, b.r * 2.8, energy * (1.34 + 0.84 * peak));
    b.light(c, path[55], b.r * 1.6, energy * front * 0.86);
    c.dot(point, b.width * 4.9, b.rgb, energy, true);
}

fn cracks(c: &mut Canvas, b: &Brush) {
    if b.r <= 0. || b.l.count == 0 {
        return;
    }
    let mut rng = Random(b.l.seed);
    let energy = b.envelope(0.032, 0.69);
    if energy <= 0. {
        return;
    }
    for i in 0..b.l.count {
        let angle = b.angle + TAU * ((i as f32 + rng.range(-0.31, 0.31)) / b.l.count as f32);
        let (s, k) = angle.sin_cos();
        let along = Vec3::X * k + Vec3::Z * s;
        let across = Vec3::Z * k - Vec3::X * s;
        let length = b.r * rng.range(0.64, 1.13);
        let jag = length * b.l.jitter * 1.31;
        let end = b.pos + along * length;
        let path = channel::<17>(
            b.pos,
            end,
            across * jag * 2.1,
            along * jag * 0.76,
            rng.0,
            0.,
        );
        let front = smooth(0., rng.range(0.16, 0.29), b.t);
        let weight = rng.range(0.68, 1.22);
        discharge(c, b, &path, weight, energy, front);
        for sign in [-1., 1.] {
            let idx = rng.range(3., 12.) as usize;
            let from = path[idx];
            let span = rng.range(0.18, 0.42);
            let to = from + (along * rng.range(0.28, 1.1) + across * sign) * span * length * 0.71;
            let branch = channel::<9>(from, to, along * jag * 0.71, across * jag * 0.33, rng.0, 0.);
            discharge(
                c,
                b,
                &branch,
                weight * 0.53,
                energy,
                (front - idx as f32 / 16.) / span,
            );
        }
    }
    b.light(c, b.pos, b.r, energy * 0.82);
}

pub(super) fn lightning(c: &mut Canvas, b: &Brush) {
    if b.width <= 0. || b.power <= 0. {
        return;
    }
    if b.l.kind == Kind::Cracks {
        cracks(c, b);
    } else {
        bolt(c, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        render::{Engine, View},
        scene::{Document, Scene},
    };
    use std::path::Path;

    fn scene(layer: &str) -> Scene {
        let doc = Document::parse(&format!(
            "scene Test size=144x96 dur=1.1s bg=clear\n{layer} dur=1s"
        ))
        .unwrap();
        Scene::compile(&doc, Path::new(".")).unwrap()
    }

    #[test]
    fn sweep_pivots_at_source_then_locks_to_destination() {
        for kind in ["slash", "trail"] {
            let s = scene(&format!(
                "{kind} edge from=0,1,0 to=0,4,0 sweep=.36 bend=1.7 sway=-.8 angle=61 x=0,1"
            ));
            let layer = &s.layers[0];
            let windup = Brush::evaluate(layer, 0.14);
            let root = Sweep::new(&windup).rib(&windup, 0.);
            assert_eq!(root.p, windup.pos);
            for t in [0.36, 0.361, 0.7, 0.95] {
                let b = Brush::evaluate(layer, t);
                let sweep = Sweep::new(&b);
                let tip = sweep.rib(&b, 1.);
                assert_eq!(tip.at(-1.), b.to);
                assert_eq!(tip.at(1.), b.to);
                assert!(sweep.rib(&b, 0.5).across.length() > 0.);
            }
        }
    }

    #[test]
    fn branched_paths_keep_contacts_and_interpolate_between_strikes() {
        let a = Vec3::new(1., 0.02, 0.);
        let b = Vec3::new(-2., 0.02, 0.5);
        let path = |phase| channel::<33>(a, b, Vec3::X, Vec3::Z, 7, phase);
        let p = path(1.);
        assert_eq!(p[0], a);
        assert_eq!(p[32], b);
        assert!(p.iter().all(|v| v.y == a.y));
        assert_ne!(p, path(2.));
        assert!(
            p.iter()
                .zip(path(0.9999))
                .all(|(v, w)| v.distance(w) < 0.0001)
        );
    }

    #[test]
    fn random_access_is_repeatable_and_ends_clear() {
        let mut engine = Engine::new();
        for kind in ["slash", "trail", "beam", "bolt", "cracks"] {
            let s = scene(&format!("{kind} stroke seed=97"));
            let view = View::new(&s);
            let sample = |engine: &mut Engine, time| engine.frame(&s, time, view).unwrap();
            let hit = sample(&mut engine, s.layers[0].peak());
            assert!(hit.as_chunks::<4>().0.iter().any(|p| p[3] > 64), "{kind}");
            for time in [1., 0.] {
                assert!(sample(&mut engine, time).iter().all(|v| *v == 0), "{kind}");
            }
            assert!(hit == sample(&mut engine, s.layers[0].peak()), "{kind}");
        }
    }
}
