//! Contact flares, projected markings, shock fronts and charged surfaces.
use super::*;
use glam::Mat3;

pub(super) fn geometry(c: &mut Canvas, b: &Brush<'_>) {
    if b.r < 1e-6 || b.power <= 0. {
        return;
    }
    // Diffraction and scattering occur on the near side of the light volume.
    let bias = c.bias;
    if matches!(b.l.kind, Kind::Flash | Kind::Rays | Kind::Halo) {
        c.bias += (b.r * 0.38).min(1.1);
    }
    match b.l.kind {
        Kind::Light => b.light(c, b.pos, b.r, smooth(1., 0.08, b.t)),
        Kind::Halo => {
            let a = b.envelope(0.16, 0.31);
            let pulse = 0.94 + 0.06 * (b.seconds * 9.).sin();
            c.dot(b.pos, b.r, b.rgb, a * 0.48 * pulse, true);
            c.dot(b.pos, b.r * 0.54, b.rgb, a * 0.76 * pulse, true);
            c.dot(b.pos, b.r * 0.29, b.accent, a * 0.66 * pulse, true);
            b.light(c, b.pos, b.r * 2., a * pulse);
        }
        Kind::Flash | Kind::Rays => burst(c, b),
        Kind::Ring | Kind::Wave | Kind::Seal if b.width >= 1e-6 => marking(c, b),
        _ => {}
    }
    c.bias = bias;
}

fn burst(c: &mut Canvas, b: &Brush<'_>) {
    let l = b.l;
    let t = b.t;
    let flash = l.kind == Kind::Flash;
    let mut rng = Random(l.seed);
    let fade = if flash {
        (1. - t).powi(2)
    } else {
        b.envelope(0.065, 0.75)
    };
    let r = b.r;
    let (x, y) = c.basis(Plane::Face);
    let direction = |angle: f32| {
        let v = turn(angle);
        x * v.x + y * v.y
    };
    if flash {
        let halo = r * (0.86 + 0.45 * t);
        c.dot(b.pos, halo, b.rgb, 0.63 * fade, true);
        c.dot(b.pos, halo * 0.46, b.rgb * 2., fade, true);
        c.dot(
            b.pos,
            r * (0.27 - 0.17 * t),
            b.accent * 2. + Vec3::splat(0.85 * b.power),
            fade,
            true,
        );
        // A pair of opposing, fine diffraction spikes keeps a legible strike axis.
        for side in [-1., 1.] {
            let tip = b.pos + direction(b.angle) * (r * side * (1.2 + 0.52 * t));
            c.stroke(b.pos, tip, [b.width * 1.4, 0.], b.rgb, 0.37 * fade);
            c.stroke(b.pos, tip, [b.width * 0.38, 0.], b.accent * 2.1, fade);
        }
    }
    b.light(
        c,
        b.pos,
        if flash { r * 2.85 } else { r },
        if flash { 2.2 * fade } else { 0.7 * fade },
    );
    for i in 0..l.count {
        let u = (i as f32 + rng.range(0.08, 0.92)) / l.count as f32;
        let ang = b.angle + (2. * u - 1.) * if flash { PI } else { l.spread };
        let d = direction(ang) * r;
        if flash {
            let k = rng.range(0.39, 1.18);
            let tip = b.pos + d * (k * (0.81 + 0.47 * smooth(0., 0.58, t)));
            let root = b.pos + d * (0.04 + 0.32 * t);
            let w = b.width * rng.range(0.31, 1.47) * (1. - t);
            c.stroke(root, tip, [w, 0.], b.rgb * 1.25, fade);
            c.stroke(root, tip, [w * 0.32, 0.], b.accent * 2.4, fade);
        } else {
            let v = (t - rng.range(-0.093, 0.12)) * rng.range(1., 1.42);
            let a = fade * smooth(0., 0.08, v) * smooth(1., 0.48, v) * rng.range(0.43, 1.);
            let travel = 1. - (1. - v.clamp(0., 1.)).powi(2);
            let distance = rng.range(0.68, 1.35);
            let tip = b.pos + d * (distance * (0.52 + travel * 0.58));
            let root = b.pos + d * (distance * (rng.range(0.11, 0.4) + travel * 0.62));
            let w = b.width * rng.range(0.27, 1.45) * (1. - 0.52 * t);
            let ridge = root.lerp(tip, 0.76);
            let tint = b.rgb.lerp(b.accent, rng.next().powi(3)) * 1.4;
            c.stroke(root, ridge, [0., w], tint, a);
            c.stroke(ridge, tip, [w, 0.], tint, a);
            if i % 5 == 0 {
                let delta = direction(ang + PI * 0.5) * w * 4.;
                c.stroke(
                    root.lerp(ridge, 0.47) + delta,
                    tip + delta,
                    [0., 0.42 * w],
                    b.accent,
                    a,
                );
            }
        }
    }
}

// Transform a raster sample through the inverse plane homography. Its third
// coordinate is inverse depth. This keeps the subpixel lines on the grid even
// at grazing angles, where an affine ellipse would detach from the ground.
fn plane(
    c: &mut Canvas,
    b: &Brush<'_>,
    extent: f32,
    mut paint: impl FnMut(Vec2, f32) -> (Vec3, f32),
) {
    plane_pixels(c, b, extent, |c, i, z, uv, aa| {
        let (rgb, alpha) = paint(uv, aa);
        c.put(i, z, rgb, alpha);
    });
}

pub(super) fn plane_pixels(
    c: &mut Canvas,
    b: &Brush<'_>,
    extent: f32,
    mut visit: impl FnMut(&mut Canvas, usize, f32, Vec2, f32),
) {
    let (u, v) = c.basis(b.l.plane);
    let center = c.project(b.pos);
    if center.z < 0.1 {
        return;
    }
    let origin = center.truncate().extend(1.) * center.z;
    let axis = |d: Vec3| {
        let sign = if d.dot(Vec3::from_array(c.cam.forward())) < 0. {
            -1.
        } else {
            1.
        };
        let p = c.project(b.pos + d * sign);
        (p.truncate().extend(1.) * p.z - origin) * sign
    };
    let matrix = Mat3::from_cols(axis(u), axis(v), origin);
    if matrix.determinant().abs() < 1e-5 {
        return;
    }
    let inv = matrix.inverse();
    let mut lo = center.truncate();
    let mut hi = lo;
    for corner in [u + v, u - v, -u + v, -u - v] {
        let p = c.project(b.pos + corner * extent);
        if p.z < 0.05 {
            lo = Vec2::ZERO;
            hi = vec2(c.w as f32, c.h as f32);
            break;
        }
        lo = lo.min(p.truncate());
        hi = hi.max(p.truncate());
    }
    let (x0, y0, x1, y1) = c.bounds(lo - 1., hi + 1.);
    for y in y0..y1 {
        let row = inv.y_axis * (y as f32 + 0.5) + inv.z_axis;
        for x in x0..x1 {
            let coord = row + inv.x_axis * (x as f32 + 0.5);
            if coord.z <= 0. {
                continue;
            }
            let depth = 1. / coord.z;
            let uv = coord.truncate() * depth;
            if uv.length_squared() > extent * extent {
                continue;
            }
            let dx = inv.x_axis.truncate() - uv * inv.x_axis.z;
            let dy = inv.y_axis.truncate() - uv * inv.y_axis.z;
            let aa = depth * (0.5 * (dx.length_squared() + dy.length_squared())).sqrt();
            visit(c, y * c.w + x, depth, uv, aa);
        }
    }
}

/// Box-filtered stripe, including widths below a single pixel.
#[inline]
fn stripe(d: f32, width: f32, pixel: f32) -> f32 {
    (((width + pixel) * 0.5 - d.abs()).min(width) / pixel).clamp(0., 1.)
}

fn marking(c: &mut Canvas, b: &Brush<'_>) {
    let l = b.l;
    let t = b.t;
    let wave = l.kind == Kind::Wave;
    let seal = l.kind == Kind::Seal;
    let a = if wave {
        smooth(1., 0.12, t)
    } else {
        b.envelope(0.13, 0.24)
    };
    let scale = if wave {
        1. - 0.94 * (1. - t).powi(3)
    } else if seal {
        0.66 + 0.34 * smooth(0., 0.23, t)
    } else {
        1.
    };
    let r = b.r * scale;
    let w = b.width * (if wave { 1. - 0.61 * t } else { 1. });
    let angle = b.angle + if seal { b.seconds * l.speed * 0.78 } else { 0. };
    let jitter = if wave { l.jitter * r * 0.52 } else { 0. };
    let extent = r + 3. * w + jitter + if seal { r * 0.09 } else { 0. };
    let rot = turn(-angle);
    plane(c, b, extent, |uv, pixel| {
        let d = uv.length();
        if seal {
            return sigil(b, uv / r, d / r, pixel / r, angle, a);
        }
        let mut dist = d - r;
        let mut fragments = 1.;
        let mut curl = 0.;
        let mut breakup = 1.;
        if wave && jitter > pixel * 0.01 && dist.abs() < jitter + 6. * w {
            let p = rot.rotate(uv) / r;
            let slow = noise(p.x * 4.7 + t, p.y * 4.7 - t, l.seed);
            let fast = noise(p.x * 21. + t, p.y * 21. - t, l.seed ^ 91);
            dist -= (slow * 1.42 + fast * 0.58 - 1.) * jitter;
            fragments = 0.52 + 0.48 * smooth(0.12, 0.62, fast);
            curl = (1. - slow) * jitter;
            breakup = smooth(0.24, 0.69, slow * 0.72 + fast * 0.28);
        }
        let core = stripe(dist, w * 0.85, pixel);
        let line = stripe(dist - 0.26 * w, w * 0.28, pixel);
        let skirt = smooth(2.8, 0., dist.abs() / w).powi(2);
        let mut body = core * 0.92 + skirt * 0.37;
        let mut rim = line * 0.93;
        if wave {
            let wake = smooth(-4.4 * w, 0., dist) * smooth(0., -0.45 * w, dist);
            let echo = stripe(dist + 1.72 * w + 2. * curl, w * 0.29, pixel) * breakup;
            body += 0.32 * wake + echo * 0.64;
            rim += echo * 0.31;
        }
        let coverage = (body + rim).min(1.);
        (
            (b.rgb * body + b.accent * rim) / coverage.max(0.001),
            a * fragments * coverage,
        )
    });
    if seal {
        rosette(c, b, r, angle, a)
    }
    let light_pos = if l.plane == Plane::Ground {
        b.pos + Vec3::Y * 0.24
    } else {
        b.pos
    };
    b.light(c, light_pos, r * 1.72, a);
}

// Counter-rotating bands. Repeat the artwork in local polar coordinates so
// distance filtering scales with perspective and with the requested resolution.
fn sigil(b: &Brush<'_>, p: Vec2, r: f32, px: f32, angle: f32, a: f32) -> (Vec3, f32) {
    let count = b.l.count;
    let angle_at = p.y.atan2(p.x);
    let w = b.width / b.r;
    let line = |d, weight| stripe(d, w * weight, px);
    let mut ink = line(r - 1., 1.)
        + line(r - 0.965, 0.36)
        + line(r - 0.792, 0.84)
        + line(r - 0.74, 0.36)
        + line(r - 0.47, 0.44)
        + line(r - 0.362, 0.55);
    let mut gleam = line(r - 0.81, 0.51) + line(r - 0.22, 0.91);
    if count > 0 {
        let step = TAU / count as f32;
        let local = |t: f32| ((t + step * 0.5).rem_euclid(step) - step * 0.5).abs();
        let theta = local(angle_at - angle);
        let cross = local(angle_at - 2. * b.angle + angle);
        let span = step.min(0.74);
        if r > 0.8 {
            let ticking = local(8. * theta) * 0.125;
            let tick_height = if theta < step * 0.03 { 0.045 } else { 0.019 };
            ink += line(ticking, 0.52) * line(r - 0.947, tick_height / w);
            // Engraved kite, eye and double chevron between spokes.
            let kite = (r - 0.866).abs() + cross * (0.51 / span);
            let chevron = (r - 0.866).abs() + (step * 0.5 - cross) * (0.38 / span);
            gleam += line(kite - 0.046, 0.68) + line(kite, 1.74);
            ink += line(chevron - 0.032, 0.56) + line(chevron - 0.064, 0.56);
            let star = (r - 1.).abs() + theta * 1.7;
            gleam += line(star - 0.042, 0.9) + line(star, 2.2);
        } else {
            let ray = theta * r;
            ink += line(ray, 0.5) * smooth(0.64, 0.72, r) * smooth(0.79, 0.77, r);
            gleam += line((r - 0.744).abs() + ray * 1.12, 2.47);
            let petal = (r - 0.32).abs() + cross * (0.23 / span);
            gleam += line(petal - 0.105, 0.57);
        }
    }
    let veil = smooth(1., 0.68, r) * 0.041 + smooth(0.16, 0., (r - 0.875).abs()) * 0.066;
    let cov = (ink + gleam + veil).min(1.);
    (
        (b.rgb * (1.11 * ink + veil) + b.accent * gleam * 0.92) / cov.max(0.001),
        a * cov,
    )
}

fn rosette(c: &mut Canvas, b: &Brush<'_>, r: f32, angle: f32, a: f32) {
    let (u, v) = c.basis(b.l.plane);
    let point = |th: f32, dist: f32| {
        let d = turn(th) * r * dist;
        b.pos + u * d.x + v * d.y
    };
    for i in 0..6 {
        let start = angle + i as f32 * PI / 3.;
        let end = start + TAU / 3.;
        c.line(
            point(start, 0.74),
            point(end, 0.74),
            b.width * 0.86,
            b.rgb,
            a,
        );
        c.line(
            point(start, 0.66),
            point(end, 0.66),
            b.width * 0.38,
            b.accent,
            a * 0.83,
        );
        let inner = 2. * b.angle - start;
        c.line(
            point(inner, 0.22),
            point(inner + TAU / 3., 0.22),
            b.width * 0.65,
            b.rgb,
            a,
        );
        c.dot(point(start, 0.74), b.width * 3.8, b.rgb, a * 0.65, true);
    }
}

pub(super) fn plasma(c: &mut Canvas, b: &Brush<'_>) {
    if b.r < 1e-6 || b.power <= 0. {
        return;
    }
    let center = c.project(b.pos);
    if center.z < 0.1 {
        return;
    }
    let bias = c.bias;
    if b.l.kind == Kind::Warp {
        let r = b.r * (1. - 0.93 * (1. - b.t).powi(2));
        let a = b.envelope(0.08, 0.7);
        c.bias += b.r.min(1.2);
        c.warp(b.pos, r, b.width, b.l.warp * b.power * a, false);
        c.bias = bias;
        return;
    }
    let t = b.seconds * b.l.speed;
    let phase = (b.l.seed % 719) as f32;
    let portal = b.l.kind == Kind::Portal;
    let fade = b.envelope(0.14, 0.22);
    let open = smooth(0., 0.21, b.t);
    let close = smooth(1., 0.82, b.t);
    let radius = b.r * (0.22 + 0.78 * open * close) * (1. + 0.016 * (13. * t + phase).sin());
    let pixel = 1. / (c.ppu(center.z) * radius);
    if fade <= 0. || pixel > 40. {
        return;
    }
    let w = (b.width / b.r).min(1.);
    // The source illuminates the scene behind it. Occlude that spill along
    // with the plate so it cannot print a silhouette on the portal's core.
    let pulse = 1. + 0.08 * (t * 20. + phase).sin();
    b.light(
        c,
        b.pos,
        3.2 * radius,
        fade * pulse * if portal { 2.35 } else { 1.16 },
    );
    if portal {
        c.bias += (0.34 * b.r).min(0.6);
        c.warp(
            b.pos,
            radius * 1.85,
            b.width,
            b.l.warp * fade * b.power * 1.56,
            true,
        );
        disk(c, b, radius, pixel, t, fade, w);
    } else {
        sphere(c, b, radius, pixel, t, fade, w);
    }
    strands(c, b, radius, t, fade, portal);
    c.bias = bias;
}

// Smooth ridges with a hot center and longer low-intensity skirts.
#[inline]
fn ridge(dist: f32, width: f32) -> f32 {
    let u = dist / width.max(0.0001);
    1. / (1. + u * u)
}

fn disk(c: &mut Canvas, b: &Brush<'_>, r: f32, px: f32, t: f32, fade: f32, w: f32) {
    let seed = b.l.seed;
    let width = 0.045 + w * 0.68;
    let turn_rate = 2.05 * t;
    // Use Cartesian samples in a radially sheared domain. The noise and the
    // orbital threads join cleanly through a full turn without an angular seam.
    c.quad(b.pos, Vec2::splat(r * 1.55), b.angle, |x, y| {
        let p = vec2(x, y) * 1.55;
        let d = p.length();
        if d > 1.55 {
            return (Vec3::ZERO, 0.);
        }
        if d < 0.34 {
            return (b.rgb * 0.0015, fade);
        }
        let angle = 5.4 * (d - 0.7) - turn_rate;
        let uv = turn(angle).rotate(p);
        let n = noise(uv.x * 2.6, uv.y * 2.6 + t * 0.63, seed);
        let grain = noise(uv.x * 8.1, uv.y * 8.1 - t, seed ^ 173);
        let ridges = noise(uv.x * 16. + n, uv.y * 16. - t * 2., seed ^ 25);
        let turbulence = 0.62 * n + 0.25 * grain + 0.13 * ridges;
        let sweep = uv.y * (1.2 * uv.x - 0.5);
        let field = (0.59 + 0.59 * sweep + 1.66 * (turbulence - 0.5)).clamp(0.1, 1.6);
        let shell = d - 0.731 - width * (0.34 * sweep + turbulence - 0.5);
        let stream = d - 0.936 - width * (sweep * 0.86 + 1.96 * (turbulence - 0.5));
        let river = ridge(stream, width * 0.72) * field;
        let peak = ridge(shell, width * 0.36) * field;
        let silk = ridge(stream + width * (0.24 - grain), px * 0.45 + w * 0.076) * field;
        let circle = stripe(shell, width * 0.25, px);
        let inner = d - 0.61 - 0.012 * (n - 0.5);
        let horizon = ridge(inner, px * 0.48 + w * 0.046) * smooth(0.13, 0.73, grain);
        let clouds = smooth(0.5, 0.85, d) * smooth(1.51, 0.89, d);
        let plume = clouds * smooth(0.34, 0.81, turbulence).powi(2) * 1.24;
        let light = (peak * 1.14 + river * 0.88 + silk * 0.56 + plume + circle * 0.58)
            * smooth(0.36, 0.72, d);
        let core = smooth(0.79, 0.54, d);
        let shadow = 0.0015
            + smooth(0.34, 0.61, d) * (0.02 * d * d * turbulence + 0.108 * ridge(inner, 0.047));
        let coverage =
            (core + 0.25 * clouds + light * 1.4 + horizon).min(1.) * smooth(1.54, 1.31, d);
        let rgb = b.rgb * (light + core * shadow + horizon * 1.05)
            + b.accent
                * (circle * field * 0.94
                    + peak.powi(2) * 0.47
                    + silk * grain * 0.35
                    + horizon * 0.32);
        let alpha = coverage * fade;
        (rgb / coverage.max(0.07), alpha)
    });
}

// Solve each camera ray against a world-space sphere. Rotate the surface and
// embedded filaments together, with true foreshortening towards the limb.
fn sphere(c: &mut Canvas, b: &Brush<'_>, r: f32, px: f32, t: f32, fade: f32, w: f32) {
    let p = c.project(b.pos);
    let (x_axis, y_axis) = c.basis(Plane::Face);
    let forward = Vec3::from_array(c.cam.forward());
    let near = c.project(b.pos + forward);
    let tilt = (p - near).truncate() * (near.z / c.ppu(1.));
    let central_ray = forward + tilt.x * x_axis - tilt.y * y_axis;
    let rad_px = 1. / px;
    let bounds = rad_px * (1.32 + tilt.length()) * p.z / (p.z - 1.24 * r).max(0.05);
    let (x0, y0, x1, y1) = c.bounds(p.truncate() - bounds, p.truncate() + bounds);
    let seed = b.l.seed;
    let q = glam::Quat::from_rotation_x(0.61 + t * 1.11)
        * glam::Quat::from_rotation_y(-1.85 * t)
        * glam::Quat::from_axis_angle(forward, b.angle);
    for y in y0..y1 {
        let dy = (p.y - y as f32 - 0.5) * px;
        for x in x0..x1 {
            let dx = (x as f32 + 0.5 - p.x) * px;
            let offset = x_axis * dx + y_axis * dy;
            let ray = central_ray + offset * (r / p.z);
            let ray_len2 = ray.length_squared();
            let k = -ray.dot(offset) / ray_len2;
            let closest = offset + ray * k;
            let d2 = closest.length_squared();
            if d2 > 1.64 {
                continue;
            }
            let d = d2.sqrt();
            let hit = k - ((1. - d2).max(0.) / ray_len2).sqrt();
            let depth = p.z + r * hit;
            let i = y * c.w + x;
            if c.coverage(i, depth) == 0. {
                continue;
            }
            let n = q * (offset + ray * hit);
            let a = noise(
                n.x * 2.4 + n.z * 1.6,
                n.y * 2.3 - n.z * 1.2 + t * 0.43,
                seed,
            );
            let swirl = turn(2.3 * a + 0.8 * n.z).rotate(n.truncate());
            let v = swirl * 2.7 + vec2(n.z * 0.73, -t * 0.64);
            let fold = noise(v.x, v.y, seed ^ 183);
            let fil = noise(v.x * 2.6 + fold, v.y * 2.6 - t, seed ^ 56);
            let grit = noise(v.x * 6.1 + a, v.y * 6.1 + t * 1.6, seed ^ 74);
            let field = 0.57 * fold + 0.28 * fil + 0.15 * grit;
            let shell = d - 0.957 - w * 0.87 * (field - 0.48);
            let hot = ridge(shell, 0.018 + w * 0.24);
            let corona = ridge(shell, 0.058 + w * 0.37) * smooth(1.28, 1.055, d);
            let rim = stripe(shell, 0.012 + w * 0.14, px);
            let body = smooth(1.029, 0.88, d);
            let cloud = 0.033 + 0.72 * field.powi(3) + 0.08 * a;
            let vein = ridge(field - 0.47, 0.021 + w * 0.08) * smooth(0.14, 0.89, a);
            let ribbon = ridge(fold - 0.64 + 0.34 * (fil - 0.5), 0.029) * (1. - 0.65 * d);
            let core = ridge(d, 0.18) * (0.64 + 0.68 * a);
            let energy = cloud + 0.85 * vein + ribbon * 0.58 + core * 1.44;
            let white = 0.57 * vein.powi(2) + 0.13 * ribbon + 0.89 * core.powi(2);
            let tint = b.rgb * (energy * body + hot * (0.34 + a) + corona * 0.4)
                + b.accent * (white * body + hot * 0.16 + rim * (0.31 + field));
            let coverage = body.max(corona) * smooth(1.27, 1.13, d);
            c.put(i, depth, tint / coverage.max(0.22), coverage * fade);
        }
    }
}

fn strands(c: &mut Canvas, b: &Brush<'_>, r: f32, t: f32, fade: f32, portal: bool) {
    let (u, v) = c.basis(Plane::Face);
    let forward = Vec3::from_array(c.cam.forward());
    let mut rng = Random(b.l.seed ^ 459);
    let width = b.width.min(b.r) * r / b.r;
    for i in 0..if portal { 110 } else { 56 } {
        let thread = i < if portal { 25 } else { 11 };
        let speed = rng.range(1.4, 4.7);
        let phase = b.angle + rng.next() * TAU + t * speed;
        let span = if thread {
            rng.range(0.73, 3.33)
        } else {
            rng.range(0.024, 0.32)
        };
        let start = if portal {
            rng.range(0.724, 1.12)
        } else {
            rng.range(0.99, 1.11)
        };
        let drift = if portal {
            rng.range(0.09, 0.64)
        } else {
            rng.range(0.018, 0.32)
        };
        let tilt = rng.signed() * 0.32;
        let noise_phase = rng.next() * TAU;
        let pos = |s: f32| {
            let a = phase - s * span;
            let d = turn(a);
            let growth = if thread { s } else { 0.85 + 0.15 * s };
            let radius = start + drift * growth + 0.035 * (a * 3. + noise_phase + t).sin();
            b.pos + r * (radius * (u * d.x + v * d.y) + forward * (tilt * (a + noise_phase).sin()))
        };
        let light = rng.range(0.34, 1.) * (0.7 + 0.3 * (phase * 2. + noise_phase).sin());
        let color = b.rgb.lerp(b.accent, rng.next().powi(2) * 0.91);
        let w = width * rng.range(0.026, 0.118);
        let a = light * fade;
        if thread {
            let steps = (span * 17.).ceil() as usize;
            let mut head = pos(0.);
            let mut last = 0.;
            for j in 1..=steps {
                let s = j as f32 / steps as f32;
                let tail = pos(s);
                let next = (s * PI).sin().max(0.) * w;
                c.stroke(head, tail, [last, next], color * 1.5, a);
                head = tail;
                last = next;
            }
        } else {
            let p = pos(1.);
            c.stroke(p, pos(0.55), [w * 0.85, 0.], color, a * 0.76);
            c.dot(p, w * 1.33, color * 2.1, a, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Document;

    fn shot(layers: &str) -> Scene {
        let text = format!("scene test size=240x160 bloom=0\n{layers}");
        Scene::compile(&Document::parse(&text).unwrap(), Path::new(".")).unwrap()
    }

    #[test]
    fn ring_tracks_projected_ground_in_both_views() {
        let scene = shot("ring track pos=floor plane=ground radius=2.2 width=.16");
        let mut engine = Engine::new();
        for reverse in [false, true] {
            let view = View {
                bg: Backdrop::Clear,
                reverse,
                ..View::new(&scene)
            };
            let frame = engine.frame(&scene, 0.4, view).unwrap();
            let cam = Camera::new(240, 160, reverse);
            for axis in [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z] {
                let [x, y, _] = cam.project((axis * 2.2 + Vec3::Y * 0.02).to_array());
                let i = (x as usize + 240 * y as usize) * 4;
                assert!(frame[i + 3] > 90);
            }
        }
    }

    #[test]
    fn portal_occludes_its_spill_and_seeks_exactly() {
        let s = shot("portal well spill=2 seed=12");
        let v = View::new(&s);
        let mut e = Engine::new();
        let peak = e.frame(&s, 0.35, v).unwrap();
        let [x, y, _] = Camera::new(240, 160, false).project(s.layers[0].pos.to_array());
        let i = (x as usize + 240 * y as usize) * 4;
        assert!(peak[i..i + 3].iter().all(|&x| x < 20));
        assert_ne!(peak, e.frame(&s, 0.66, v).unwrap());
        assert_eq!(peak, e.frame(&s, 0.35, v).unwrap());
        assert_eq!(e.frame(&s, 1., v).unwrap(), e.neutral(v).unwrap());
    }
}
