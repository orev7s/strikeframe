//! Random-access sprays. Each particle owns a stable stream and an analytic flight
//! path so scrubbing, frame rate, and other particles' lifetimes cannot change it.
use super::*;
use glam::Quat;

#[derive(Clone, Copy)]
struct Body {
    p: Vec3,
    v: Vec3,
}

impl Body {
    /// Integrate dv/dt = -drag*v - gravity*Y. The series also covers drag=0.
    fn fly(self, t: f32, drag: f32, gravity: f32) -> Body {
        let x = t * drag;
        let (a, b) = if x < 0.01 {
            (
                t * (1. - x * (0.5 - x / 6.)),
                t * t * (0.5 - x * (1. / 6. - x / 24.)),
            )
        } else {
            let a = -(-x).exp_m1() / drag;
            (a, (t - a) / drag)
        };
        Body {
            p: self.p + self.v * a - Vec3::Y * (gravity * b),
            v: self.v * (1. - drag * a) - Vec3::Y * (gravity * a),
        }
    }
}

struct Flight {
    body: Body,
    launch: Body,
    drag: f32,
    gravity: f32,
    elapsed: f32,
    impact: f32,
    spin_time: f32,
}

fn trajectory(mut launch: Body, mut t: f32, drag: f32, g: f32, bounce: f32) -> Flight {
    let mut impact = 0.;
    let mut spin_time = 0.;
    let mut spin = 1.;
    launch.p.y = launch.p.y.max(0.);
    let mut collision = 0;
    loop {
        let end = launch.fly(t, drag, g);
        // With upward acceleration the minimum may lie strictly inside the step.
        let mut hi = t;
        if g < 0. && launch.v.y < 0. && end.v.y > 0. {
            let s = launch.v.y / g;
            hi = if drag == 0. {
                s
            } else {
                (s * drag).ln_1p() / drag
            };
        }
        if end.p.y >= 0. && (hi == t || launch.fly(hi, drag, g).p.y >= 0.) {
            return Flight {
                body: end,
                launch,
                drag,
                gravity: g,
                elapsed: t,
                impact,
                spin_time: spin_time + spin * t,
            };
        }
        // Find the descending crossing, then apply the impulse at contact, never
        // at the end of the frame. Horizontal momentum is damped by floor friction.
        let mut lo = 0.;
        for _ in 0..19 {
            let mid = (lo + hi) * 0.5;
            if launch.fly(mid, drag, g).p.y > 0. {
                lo = mid
            } else {
                hi = mid
            }
        }
        launch = launch.fly(lo, drag, g);
        launch.p.y = 0.;
        impact = (-launch.v.y).max(0.);
        launch.v *= vec3(0.76, -bounce, 0.76);
        t -= lo;
        spin_time += spin * lo;
        spin *= 0.65;
        collision += 1;
        // Settle a diminishing train of rebounds. Bound work for perfectly elastic shots.
        if (launch.v.y < 0.055 && g >= 0.) || collision >= 32 {
            launch.v.y = 0.;
            return Flight {
                body: launch.fly(t, drag + 9., 0.),
                launch,
                drag: drag + 9.,
                gravity: 0.,
                elapsed: t,
                impact,
                spin_time: spin_time + spin * t.min(0.08),
            };
        }
    }
}

struct Speck {
    flight: Flight,
    rand: Random,
    size: f32,
    age: f32,
    u: f32,
    alpha: f32,
}

pub(super) fn spray(c: &mut Canvas, b: &Brush<'_>) {
    let l = b.l;
    if l.count == 0 || b.width < 1e-6 || b.power <= 0. {
        return;
    }
    let mut root = Random(l.seed);
    if l.kind == Kind::Vortex {
        vortex(c, b, root);
        return;
    }
    let (x, z) = l.direction.any_orthonormal_pair();
    let dust = l.kind == Kind::Dust;
    let mut particles = Vec::with_capacity(l.count);
    let speed = l.speed * l.force.sqrt();
    let delay = if dust { 0.23 } else { 0.095 };
    for _ in 0..l.count {
        root.next();
        let mut rand = Random(root.0.wrapping_mul(0xd6e8_feb8_6659_fd93));
        let start = delay * rand.next().powi(2);
        let finish = rand.range(if l.kind == Kind::Sparks { 0.46 } else { 0.69 }, 1.);
        if !(start..finish).contains(&b.t) {
            continue;
        }
        let u = (b.t - start) / (finish - start);
        let age = (b.t - start) * l.duration;
        let phase = turn(b.angle + TAU * rand.next());
        let cos = rand.range(l.spread.cos(), 1.);
        let dir = l.direction * cos + (x * phase.x + z * phase.y) * (1. - cos * cos).sqrt();
        let energy = rand.range(0.42, 1.38);
        let radius = rand.range(0., if dust { 0.36 } else { 0.14 }) * b.r;
        let launch = Body {
            p: b.pos + dir * radius,
            v: dir * (speed * energy),
        };
        let flight = trajectory(launch, age, l.drag, l.gravity, l.bounce);
        let size = b.width * (0.32 + 1.17 * rand.next().powi(2));
        let alpha = smooth(0., if dust { 0.15 } else { 0.035 }, u)
            * smooth(1., if dust { 0.26 } else { 0.62 }, u);
        particles.push(Speck {
            flight,
            rand,
            size,
            age,
            u,
            alpha,
        });
    }
    if l.blend == Blend::Over {
        let f = Vec3::from_array(c.cam.forward());
        particles
            .sort_unstable_by(|a, b| b.flight.body.p.dot(f).total_cmp(&a.flight.body.p.dot(f)));
        if l.kind == Kind::Shards && c.stage.is_some() {
            for p in &particles {
                contact_shadow(c, p);
            }
        }
    }
    b.light(c, b.pos, b.r * 2., b.envelope(0.035, 0.88) * (1. - b.t));
    for p in particles {
        match l.kind {
            Kind::Sparks => spark(c, b, p),
            Kind::Shards => shard(c, b, p),
            Kind::Dust => puff(c, b, p),
            _ => unreachable!(),
        }
    }
}

// Project a soft contact shadow along the stage key. Use the floor sample
// positions so the shadow cannot float onto an actor or a neighboring shard.
fn contact_shadow(c: &mut Canvas, s: &Speck) {
    let Some(stage) = c.stage else { return };
    let p = s.flight.body.p;
    let distance = p.y / s.size;
    if distance >= 5. {
        return;
    }
    let anchor = p - vec3(0.77, 1., 0.46) * p.y;
    let center = c.project(anchor);
    if center.z < 0.1 {
        return;
    }
    let radius = s.size * (1.18 + 0.21 * distance);
    let reach = 1.45 * radius * c.ppu((center.z - radius).max(0.05));
    let (x0, y0, x1, y1) = c.bounds(center.truncate() - reach, center.truncate() + reach);
    let opacity = smooth(5., 0., distance) * s.alpha * 0.63;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = y * c.w + x;
            if stage.object[i] != 0 {
                continue;
            }
            let delta = (Vec3::from_array(stage.world[i]) - anchor) / radius;
            let weight = 1. - 0.66 * delta.x * delta.x - 1.38 * delta.z * delta.z;
            if weight > 0. {
                c.put(i, stage.depth[i], Vec3::ZERO, opacity * weight.powi(2))
            }
        }
    }
}

fn impact(c: &mut Canvas, b: &Brush<'_>, s: &Speck, scale: f32) {
    let f = &s.flight;
    let k = smooth(0.09, 0., f.elapsed) * smooth(0.75, 5., f.impact) * s.alpha;
    if k <= 0. {
        return;
    }
    let p = f.launch.p + Vec3::Y * 0.02;
    c.dot(p, scale * 5., b.rgb, 0.32 * k, true);
    c.dot(p, scale, b.accent * 2., k, true);
    let d = Vec3::from_array(c.cam.right()) * scale * 4.;
    for sign in [-1., 1.] {
        c.stroke(p, p + d * sign, [scale * 0.26, 0.], b.accent, k * 0.7);
    }
    b.light(c, p, scale * 12., k * 1.6);
}

fn spark(c: &mut Canvas, b: &Brush<'_>, mut s: Speck) {
    let f = &s.flight;
    let p = f.body.p + Vec3::Y * s.size * 0.6;
    let w = s.size * (1. - 0.45 * s.u);
    let heat = (1. - 0.83 * s.u) * s.rand.range(0.56, 1.16);
    let flicker = 0.83 + 0.17 * (s.age * s.rand.range(21., 47.) + TAU * s.rand.next()).sin();
    let a = s.alpha * flicker;
    let hot = b.rgb.lerp(b.accent, heat.min(1.).powi(2)) * (1.2 + heat * 2.5);
    let shutter = (0.01 + 0.097 * s.rand.next().powi(2)).min(f.elapsed);
    // After settling, continue to shorten the streak as the sliding ember stops.
    let tail = f.launch.fly(f.elapsed - shutter, f.drag, f.gravity).p;
    let span = p - tail;
    // The taper grows hotter as it catches up with the head.
    c.stroke(tail, p, [0., w * 1.55], b.rgb, 0.33 * a * heat);
    c.stroke(tail, p, [0., w * 0.64], b.rgb * (0.55 + 1.6 * heat), a);
    c.stroke(p - span * 0.63, p, [0., w * 0.34], hot, a);
    c.dot(p, w * 3.6, b.rgb, 0.35 * a * heat, true);
    c.dot(p, w * 0.77, hot, a, false);
    impact(c, b, &s, w * 1.6);
}

fn shard(c: &mut Canvas, b: &Brush<'_>, mut s: Speck) {
    let rand = &mut s.rand;
    let r = s.size * (1. - 0.48 * s.u.powi(3));
    let spin = rand.range(8., 21.) * s.flight.spin_time;
    let q = Quat::from_rotation_y(rand.next() * TAU + spin * 0.58)
        * Quat::from_rotation_z(rand.next() * TAU + spin)
        * Quat::from_rotation_x(rand.next() * TAU - spin * 0.39);
    let x = q * Vec3::X * r * 0.38;
    let y = q * Vec3::Y * r * rand.range(0.65, 1.42);
    let z = q * Vec3::Z * r * 0.25;
    let poles = [y * 1.23 + x * 0.21, -y * 0.64 - z * 0.27];
    let waist = [x, z * 0.76, -x * 0.84, -z];
    let lift = waist.iter().chain(&poles).map(|a| -a.y).fold(0., f32::max);
    let mut p = s.flight.body.p;
    p.y = p.y.max(lift);
    let eye = -Vec3::from_array(c.cam.forward());
    let key = vec3(0.72, 1., 0.25).normalize();
    let half = (eye + key).normalize();
    let base = b.rgb * rand.range(0.62, 1.18);
    for pole in poles {
        for i in 0..4 {
            let a = waist[i];
            let d = waist[(i + 1) % 4];
            let mut n = (a - pole).cross(d - pole).normalize_or_zero();
            if n.dot(pole) < 0. {
                n = -n
            }
            let facing = n.dot(eye);
            if facing <= 0. {
                continue;
            }
            let diffuse = (0.5 + 0.5 * n.dot(key)).powi(2);
            let glint = n.dot(half).max(0.).powi(22);
            let edge = (1. - facing).powi(3);
            let color = base * (0.09 + diffuse * 0.98) + b.accent * (glint * 2. + edge * 0.32);
            let tip = color * 0.63 + base * 0.22;
            c.tri(
                [p + pole, p + a, p + d],
                [tip, color * 1.18, color * 0.81],
                s.alpha,
            );
            c.stroke(
                p + a,
                p + pole,
                [0.045 * r, 0.],
                b.accent * (0.5 + diffuse),
                s.alpha * 0.82,
            );
            c.dot(p + a, r * 0.38, b.accent, glint * s.alpha * 0.48, true);
        }
    }
    impact(c, b, &s, r * 0.19);
}

fn puff(c: &mut Canvas, b: &Brush<'_>, mut s: Speck) {
    let seed = s.rand.0;
    let size = s.size * (0.82 + 2.3 * s.u.sqrt());
    let angle = s.rand.signed() * 0.6 + s.rand.signed() * s.age;
    let tint = b.rgb * s.rand.range(0.45, 0.77);
    let p = s.flight.body.p + Vec3::Y * size * 0.33;
    let a = s.alpha * s.rand.range(0.32, 0.59);
    let (sn, cs) = angle.sin_cos();
    let center = c.project(p);
    if center.z < 0.1 {
        return;
    }
    let radius = size * c.ppu(center.z);
    let (x0, y0, x1, y1) = c.bounds(
        center.truncate() - 1.2 * radius,
        center.truncate() + 1.2 * radius,
    );
    for y in y0..y1 {
        let dy = (center.y - y as f32 - 0.5) / radius;
        for x in x0..x1 {
            let i = y * c.w + x;
            let dx = (x as f32 + 0.5 - center.x) / radius;
            let x = (dx * cs + dy * sn) / 1.2;
            let y = dy * cs - dx * sn;
            let r2 = x * x + y * y;
            if r2 >= 1. {
                continue;
            }
            // Clip a soft volume against the actual stage surface at this pixel.
            let half_depth = (1. - r2).sqrt() * 0.66 * size;
            let visible = c.stage.map_or(1., |stage| {
                smooth(-half_depth, half_depth, stage.depth[i] + c.bias - center.z)
            });
            if visible <= 0. {
                continue;
            }
            let n = noise(x * 3. + s.u, y * 3. - s.u, seed) * 0.63
                + noise(x * 7., y * 7. + s.u, seed) * 0.26
                + noise(x * 17., y * 17., seed) * 0.11;
            let depth = 0.65 - r2 + (n - 0.5) * 0.92;
            let light = 0.57 + 0.4 * (y * cs + x * sn) + 0.23 * (n - 0.5);
            let rim = smooth(0.35, 0., depth);
            let density = smooth(-0.12, 0.51, depth) * smooth(1., 0.58, r2);
            c.put(
                i,
                center.z - half_depth,
                tint * light + b.accent * rim * 0.21,
                density * a * (0.47 + n) * visible,
            );
        }
    }
}

fn vortex(c: &mut Canvas, b: &Brush<'_>, mut rand: Random) {
    let l = b.l;
    let t = b.seconds * l.speed;
    let fade = b.envelope(0.16, 0.26);
    let spin = b.angle + TAU * t;
    let axis = Vec3::Y * l.bend;
    let center = b.pos - axis * 0.5;
    let (right, up) = c.basis(Plane::Face);
    b.light(c, b.pos, b.r * 2.2, fade * 0.75);
    for _ in 0..l.count {
        let u = (rand.next() + t * rand.range(0.47, 0.96)).rem_euclid(1.);
        let theta = spin + rand.next() * TAU + u * 3.1;
        let r = b.r * rand.range(0.58, 1.08);
        let height = rand.signed() * b.r * 0.08;
        let length = rand.range(0.09, 1.23);
        let size = b.width * (0.26 + 1.07 * rand.next().powi(3));
        let a = fade * smooth(0., 0.17, u) * smooth(1., 0.78, u) * rand.range(0.32, 1.);
        let tint = b.rgb.lerp(b.accent, rand.next().powi(3) * 0.85);
        let pos = |v: f32| {
            let angle = theta - v * length;
            let h = u - 0.13 * v * length;
            let xy = turn(angle) * r * (0.74 + 0.24 * (TAU * h).cos());
            center + axis * h + vec3(xy.x, height * (angle * 2.).sin(), xy.y)
        };
        let steps = (length * 9.).ceil() as usize;
        let head = pos(0.);
        let mut p = head;
        for i in 0..steps {
            let v = (i + 1) as f32 / steps as f32;
            let tail = pos(v);
            let w = size * 0.61;
            c.stroke(
                p,
                tail,
                [w * (1. - i as f32 / steps as f32), w * (1. - v)],
                tint,
                a * (1. - 0.75 * v),
            );
            p = tail
        }
        c.dot(head, size * 3., tint, a * 0.38, true);
        c.dot(head, size, tint * 2.1, a, false);
        let glint =
            smooth(0.82, 1., (2. * theta).sin()) * smooth(b.width * 0.74, b.width * 1.1, size);
        if glint > 0. {
            for delta in [right * 2.85, -right * 2.85, up * 4.6, -up * 4.6] {
                c.stroke(
                    head,
                    head + delta * size,
                    [size * 0.38, 0.],
                    b.accent * 1.6,
                    glint * a,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_free_flight_and_linear_drag() {
        let start = Body {
            p: Vec3::Y,
            v: vec3(1., 2., -3.),
        };
        let zero = start.fly(0.5, 0., 10.);
        assert!(zero.p.abs_diff_eq(vec3(0.5, 0.75, -1.5), 1e-6));
        assert!(zero.v.abs_diff_eq(vec3(1., -3., -3.), 1e-6));
        for k in [0.0001, 0.4, 1.8, 48.] {
            let full = start.fly(0.5, k, 10.);
            let split = start.fly(0.2, k, 10.).fly(0.3, k, 10.);
            assert!(full.p.abs_diff_eq(split.p, 2e-5));
            assert!(full.v.abs_diff_eq(split.v, 2e-5));
        }
    }

    #[test]
    fn floor_contact_and_rebound() {
        let start = Body {
            p: Vec3::Y,
            v: Vec3::ZERO,
        };
        let f = trajectory(start, 0.75, 0., 8., 0.5);
        assert!((f.elapsed - 0.25).abs() < 1e-5);
        assert!((f.body.p.y - 0.25).abs() < 1e-5);
        assert!(f.body.v.y.abs() < 1e-5);
        assert_eq!(trajectory(start, 3., 1.8, 8., 0.4).body.p.y, 0.);
        let up = Body {
            v: -Vec3::Y * 5.,
            ..start
        };
        assert!(trajectory(up, 2., 0., -10., 0.4).body.p.y > up.fly(2., 0., -10.).p.y);
    }
}
