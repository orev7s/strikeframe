//! Infinite matte floor with analytically filtered markings and area-light visibility.

use crate::rig::{PARTS, RADIUS, block_space};
use crate::{ACTOR, Camera, KEY, TARGET};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};

const CELL: f32 = 2.38;

pub(super) struct Row {
    right: Vec2,
    df_dx: Vec2,
    df_dy: Vec2,
    perspective: f32,
    falloff: f32,
}

impl Row {
    pub fn new(camera: &Camera, start: Vec3, t: f32) -> Self {
        let texel = t / camera.focal;
        let right = camera.right.xz();
        let z = right.y * camera.eye.x - right.x * camera.eye.z
            + t * camera.forward.xz().normalize().dot(start.xz());
        let length = (z - 1.30) / 8.65;
        Self {
            right,
            df_dx: grid_space(right * texel),
            df_dy: -camera.up.xz() * texel,
            perspective: texel * camera.up.y / start.y,
            falloff: 1.0 + length * length,
        }
    }

    pub fn color(&self, p: Vec3, ray: Vec3, blocky: bool) -> Vec3 {
        let x = (self.right.dot(p.xz()) - 0.3 * self.right.x + 0.16) / 15.5;
        let pool = (self.falloff + x * x).recip();
        let power = pool * pool;
        let far = vec3(0.0032, 0.0040, 0.0070);
        let lit = vec3(0.0405, 0.0530, 0.0690);
        let mut floor = far + power * lit;
        if power > 0.025 {
            // Exact partial derivatives of the plane intersection with respect to screen x and y.
            let dy = grid_space(self.df_dy + ray.xz() * self.perspective);
            let footprint = (self.df_dx * self.df_dx + dy * dy).map(f32::sqrt);
            let grid = markings(grid_space(p.xz()), footprint);
            floor += vec3(0.033, 0.034, 0.039) * (grid * (power - 0.025));
        }
        for anchor in [ACTOR, TARGET] {
            let local = vec2(p.x - anchor[0], p.z);
            if local.x > -3.4 && local.x < 2.3 && local.y.abs() < 2.3 {
                floor *= if blocky {
                    blocks_visibility(local)
                } else {
                    capsule_visibility(local)
                };
            }
        }
        floor
    }
}

// The floor stencil is rotated by two degrees relative to the line of action.
fn grid_space(p: Vec2) -> Vec2 {
    vec2(
        0.99939084 * p.x - 0.0348995 * p.y,
        0.0348995 * p.x + 0.99939084 * p.y,
    )
}

// Filter each line over its projected pixel footprint. The integrated intensity is stable
// when the spacing or output resolution changes, even in the distance.
fn markings(p: Vec2, footprint: Vec2) -> f32 {
    let d = (p - (p / CELL).round() * CELL).abs();
    let mid = Vec2::splat(CELL * 0.5) - d;
    let arm = |along: f32, across: f32, from_mid: f32, filter: f32| {
        let width = (0.009 + filter).max(0.012);
        let line = |r: f32| {
            let k = (1.0 - r * r / (width * width)).max(0.0);
            k * k * 0.013 / width
        };
        let main = line(across);
        if along.min(CELL * 0.5 - along) > 0.14 {
            return main;
        }
        let arm_length = if along < 0.14 { 0.082 } else { 0.135 };
        let end = (0.5 + (arm_length - along.min(CELL * 0.5 - along)) / filter).clamp(0.0, 1.0);
        main.max(1.5 * line(from_mid) * end)
    };
    arm(d.x, d.y, mid.y, footprint.y).max(arm(d.y, d.x, mid.x, footprint.x))
}

fn smooth(x: f32) -> f32 {
    let u = x.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

fn capsule_visibility(p: Vec2) -> f32 {
    // Project the capsule axis onto the plane normal to the light. Its silhouette is a
    // stadium there. The penumbra widens with distance from the nearest blocking point.
    let l = KEY.normalize();
    let tangent = KEY.xz().normalize();
    let along = -p.dot(tangent);
    let across = p.perp_dot(tangent);
    let slope = KEY.xz().length();
    let h = (along / slope).clamp(RADIUS, 2.0 - RADIUS);
    let end = (along - slope * h) * l.y;
    let distance = (end * end + across * across).sqrt() - RADIUS;
    let spread = 0.035 + 0.14 * (h * l.y + along * l.xz().length()).max(0.);
    let blocker = smooth(0.5 - 0.5 * distance / spread);

    // The diffuse cosine-weighted solid angle of a sphere seen from the surface.
    let d2 = p.length_squared() + RADIUS * RADIUS;
    let occlusion = RADIUS.powi(3) / (d2 * d2.sqrt()) * smooth(2.0 - d2 * 0.4);
    (1.0 - 0.695 * blocker) * (1.0 - 0.905 * occlusion)
}

fn blocks_visibility(p: Vec2) -> f32 {
    let k = block_space(KEY).xz();
    let x = block_space(vec3(p.x, 0.0, p.y)).xz();
    let mut blocked = 0.0_f32;
    let mut near = 1.0_f32;
    for part in &PARTS {
        // A box's directional shadow is the convex intersection of three strips.
        let half = part.half;
        let d = x - part.center.xz();
        let v = d + k * part.center.y;
        let side = v.abs() - half.xz() - k.abs() * half.y;
        let seam = (v.perp_dot(k).abs() - half.x * k.y.abs() - half.z * k.x.abs()) / k.length();
        let dist = side.max_element().max(seam);
        let h =
            (-d.dot(k) / k.length_squared()).clamp(part.center.y - half.y, part.center.y + half.y);
        blocked += (1.0 - blocked) * smooth(0.5 - 0.5 * dist / (0.035 + 0.24 * h));
        if part.center.y < 0.5 {
            near = near.min((d.abs() - half.xz()).max(Vec2::ZERO).length_squared());
        }
    }
    let occlusion = (1.0 - near) / (1.0 + 80.0 * near);
    (1.0 - 0.702 * blocked) * (1.0 - 0.86 * occlusion)
}
