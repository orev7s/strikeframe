//! Analytic capsules and a six-part alternate rig. Hits are local to the figure's foot point.

use glam::{Vec3, vec3};

pub(super) const RADIUS: f32 = 0.46;
const TOP: f32 = 2.0 - RADIUS;

#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub depth: f32,
    pub normal: Vec3,
    pub point: Vec3,
    ao: f32,
}

pub(super) struct Capsule {
    origin: Vec3,
    ray: Vec3,
    closest: f32,
    distance_squared: f32,
    inverse: f32,
}

impl Capsule {
    pub fn new(origin: Vec3, ray: Vec3) -> Self {
        // Work in the horizontal plane to avoid cancellation in b²-4ac at grazing angles.
        let inverse = 1.0 / (ray.x * ray.x + ray.z * ray.z);
        let closest = -(origin.x * ray.x + origin.z * ray.z) * inverse;
        let q = origin + closest * ray;
        let distance_squared = q.x * q.x + q.z * q.z;
        Self {
            origin,
            ray,
            closest,
            distance_squared,
            inverse,
        }
    }

    pub fn silhouette_distance(&self) -> f32 {
        let h = self.origin.y + self.closest * self.ray.y;
        let end_offset = h - h.clamp(RADIUS, TOP);
        let distance_squared = self.distance_squared
            + end_offset * end_offset / (self.inverse * self.ray.length_squared());
        distance_squared.sqrt() - RADIUS
    }

    pub fn hit(&self) -> Option<Hit> {
        let discriminant = RADIUS * RADIUS - self.distance_squared;
        if discriminant < 0.0 {
            return None;
        }
        let mut depth = self.closest - (self.inverse * discriminant).sqrt();
        let mut point = self.origin + depth * self.ray;
        let axis = Vec3::Y * point.y.clamp(RADIUS, TOP);
        if point.y != axis.y {
            let relative = self.origin - axis;
            let inverse = self.ray.length_squared().recip();
            let t = -relative.dot(self.ray) * inverse;
            let remainder = RADIUS * RADIUS - (relative + t * self.ray).length_squared();
            if remainder < 0.0 {
                return None;
            }
            depth = t - (inverse * remainder).sqrt();
            point = self.origin + depth * self.ray;
        }
        Some(Hit {
            depth,
            point,
            normal: (point - axis).normalize(),
            ao: 1.0,
        })
    }
}

pub(super) struct Part {
    pub center: Vec3,
    pub half: Vec3,
    bevel: f32,
}

const fn part(center: Vec3, size: Vec3, bevel: f32) -> Part {
    Part {
        center,
        half: vec3(size.x * 0.5, size.y * 0.5, size.z * 0.5),
        bevel,
    }
}

pub(super) const PARTS: [Part; 6] = [
    part(vec3(0.0, 1.79, 0.0), vec3(0.455, 0.42, 0.445), 0.056),
    part(vec3(0.0, 1.18, 0.0), vec3(0.762, 0.80, 0.40), 0.020),
    part(vec3(-0.581, 1.18, 0.0), vec3(0.374, 0.795, 0.394), 0.024),
    part(vec3(0.581, 1.18, 0.0), vec3(0.374, 0.795, 0.394), 0.024),
    part(vec3(-0.195, 0.39, 0.0), vec3(0.374, 0.78, 0.396), 0.018),
    part(vec3(0.195, 0.39, 0.0), vec3(0.374, 0.78, 0.396), 0.018),
];

/// Rotate the block figure a little toward the camera so the limbs read in both views.
pub(super) fn block_space(p: Vec3) -> Vec3 {
    vec3(
        0.42261827 * p.x + 0.9063078 * p.z,
        p.y,
        0.9063078 * p.x - 0.42261827 * p.z,
    )
}

pub(super) fn cast_blocks(origin: Vec3, ray: Vec3) -> Option<Hit> {
    let eye = block_space(origin);
    let dir = block_space(ray);
    let (nearest, normal) = blocks::<false>(eye, dir, f32::INFINITY)?;
    Some(Hit {
        depth: nearest,
        normal: block_space(normal),
        point: origin + nearest * ray,
        ao: joint_visibility(eye + nearest * dir, normal),
    })
}

pub(super) fn blocks_occlude(origin: Vec3, ray: Vec3, limit: f32) -> bool {
    blocks::<true>(block_space(origin), block_space(ray), limit).is_some()
}

fn blocks<const SHADOW: bool>(eye: Vec3, dir: Vec3, limit: f32) -> Option<(f32, Vec3)> {
    let inv = dir.recip();
    let step = dir.length_recip();
    let mut nearest = limit;
    let mut normal = Vec3::ZERO;
    for b in &PARTS {
        let center = b.center - eye;
        let a = (center - b.half) * inv;
        let c = (center + b.half) * inv;
        let mut t = a.min(c).max_element();
        if SHADOW {
            t = t.max(0.);
        }
        let far = a.max(c).min_element().min(nearest);
        if t > far {
            continue;
        }
        // Most rays hit on the first sample. Only the small bevels require refinement.
        let inner = b.half - b.bevel;
        for _ in 0..12 {
            let p = t * dir - center;
            let q = p - p.clamp(-inner, inner);
            let d = q.length() - b.bevel;
            if d < 0.00004 {
                if SHADOW {
                    return Some((t, Vec3::ZERO));
                }
                nearest = t;
                normal = q.normalize();
                break;
            }
            t += step * d;
            if t >= far {
                break;
            }
        }
    }
    (nearest < limit).then_some((nearest, normal))
}

// Approximate local occlusion from adjacent limbs at two distances along the normal.
// A lone flat face has full visibility. Gaps between adjacent faces gather less light.
fn joint_visibility(point: Vec3, normal: Vec3) -> f32 {
    let mut visibility = 1.0_f32;
    for part in &PARTS {
        let delta = point - part.center;
        for (range, weight) in [(0.06, 0.27), (0.24, 0.13)] {
            let projected = (delta + range * normal).abs() - part.half;
            let gap = projected.max(Vec3::ZERO).length();
            visibility *= 1.0 - weight * (1.0 - gap / range).max(0.);
        }
    }
    visibility
}

pub(super) fn shade(hit: Hit, ray: Vec3, id: u8) -> Vec3 {
    let n = hit.normal;
    let v = -ray.normalize();
    let key = crate::KEY.normalize();
    let side = vec3(1.65, 1.0, 0.89).normalize();
    let h = (key + v).normalize();
    let nl = n.dot(side);
    let nv = n.dot(v).max(0.);
    let nh = n.dot(h).max(0.);
    // Side fill, a broad GGX reflection from the key, and a grazing rose strip light.
    let wrap = if id == 1 { 0.127 } else { 0.05 };
    let diffuse = 0.5 * (nl + (nl * nl + wrap).sqrt());
    let rough = if id == 1 { 0.23 } else { 0.149 };
    let lobe = rough / (1.0 + (rough - 1.) * nh * nh);
    let shine = lobe * lobe * diffuse.min(1.0);
    let border = (1.0 - nv).powi(2) * (1.0 - 0.25 * nv);
    let altitude = hit.point.y;
    let ao = hit.ao * (1.0 - 0.82 / (1.0 + 43.0 * altitude * altitude));
    let sky = n.y.max(0.);
    let color = if id == 1 {
        let fill = vec3(0.467, 0.454, 0.445) + Vec3::splat(0.149 * sky);
        let key = vec3(0.580, 0.577, 0.565) * diffuse;
        let reflected = fill + key;
        // Smoothly compress only the bright softbox reflections.
        let excess = (reflected - 0.56).max(Vec3::ZERO);
        let tone = reflected - excess * excess * 0.92;
        tone + Vec3::splat(0.048 * shine) + vec3(-0.147, -0.109, -0.035) * border
    } else {
        let fill = vec3(0.079, 0.087, 0.097) + vec3(0.105, 0.098, 0.109) * sky;
        let key = vec3(0.135, 0.151, 0.167) * diffuse;
        let rim = vec3(0.252, 0.119, 0.154) * border * (1.0 + n.y.min(0.0));
        fill + key + Vec3::splat(0.47 * shine) + rim
    };
    (color * ao).clamp(Vec3::ZERO, Vec3::ONE)
}
