//! World-space visibility for the active shutter sample. No per-light image,
//! mesh reskinning, view-dependent caster culling, or per-ray allocations.
mod bvh;
use bvh::{Beam, Bounds, Tree};
use glam::{Vec3, Vec4, vec3};
use std::sync::{
    LazyLock,
    atomic::{AtomicUsize, Ordering},
};
use strike_stage::{ACTOR, CAPSULE_RADIUS, TARGET, blocks_occlude};

const MAX_WORK: usize = 512_000_000;
const TAPS: usize = 24;
const ALL: u32 = (1 << TAPS) - 1;

struct Disk {
    taps: [(f32, f32); TAPS],
    groups: [(Vec4, Vec4); TAPS / 4],
}

// Equal-area spiral across the emitter. Keep the same pattern at every
// position, time and shutter sample, independent of worker scheduling.
static DISK: LazyLock<Disk> = LazyLock::new(|| {
    let taps: [_; TAPS] = std::array::from_fn(|i| {
        let radius = ((i as f32 + 0.5) / TAPS as f32).sqrt();
        let (y, x) = (i as f32 * 2.399_963_1).sin_cos();
        (radius * x, radius * y)
    });
    let groups = std::array::from_fn(|i| {
        let group = &taps.as_chunks::<4>().0[i];
        (
            Vec4::from_array(group.map(|(x, _)| x)),
            Vec4::from_array(group.map(|(_, y)| y)),
        )
    });
    Disk { taps, groups }
});

pub(in crate::render) struct Shadows {
    stage: Option<bool>,
    meshes: Vec<Tree>,
    work: AtomicUsize,
}

// Charge blocks of traversal work. Most pixels miss the expanded bounds
// entirely and never touch the counter. Excess work fails the whole sample.
struct Work<'a> {
    total: &'a AtomicUsize,
    local: usize,
}

impl Work<'_> {
    fn flush(&mut self) -> bool {
        let delta = std::mem::take(&mut self.local);
        self.total.fetch_add(delta, Ordering::Relaxed) + delta > MAX_WORK
    }
}

impl Shadows {
    pub(in crate::render) fn new(stage: Option<bool>) -> Self {
        Self {
            stage,
            meshes: Vec::new(),
            work: AtomicUsize::new(0),
        }
    }

    pub(super) fn push(&mut self, faces: Vec<[Vec3; 3]>, opacity: f32) {
        self.meshes.push(Tree::build(faces, opacity));
    }

    pub(in crate::render) fn over_budget(&self) -> bool {
        self.work.load(Ordering::Relaxed) > MAX_WORK
    }

    pub(in crate::render) fn visibility(
        &self,
        p: Vec3,
        n: Vec3,
        dir: Vec3,
        distance: f32,
        slope: f32,
    ) -> f32 {
        // Include the stage's bevel solver tolerance, and a few more ULPs
        // for translated meshes. This bias is independent of camera depth.
        let bias = 0.0001 + 8. * f32::EPSILON * p.abs().max_element();
        let origin = p + n * bias;
        let beam = Beam::new(origin, dir, distance, slope);
        if self.over_budget() {
            return 1.;
        }
        let mut work = Work {
            total: &self.work,
            local: 0,
        };
        let mut open = ALL;
        let mut through = [1.; TAPS];
        let mut translucent = false;
        if let Some(blocky) = self.stage {
            let r = if blocky { 0.82 } else { CAPSULE_RADIUS };
            let extent = vec3(r, 1., r);
            for anchor in [ACTOR, TARGET] {
                let foot = Vec3::from_array(anchor);
                let center = foot + Vec3::Y;
                if !beam.intersects(Bounds {
                    lo: center - extent,
                    hi: center + extent,
                }) {
                    continue;
                }
                let p = origin - foot;
                let mut hit = |d| {
                    if blocky {
                        work.local += 6;
                        blocks_occlude(p, d, distance)
                    } else {
                        work.local += 1;
                        capsule(p, d, distance)
                    }
                };
                if slope <= 0. {
                    if hit(dir) {
                        open = 0;
                    }
                } else {
                    let mut bits = open;
                    while bits != 0 {
                        let j = bits.trailing_zeros();
                        bits &= bits - 1;
                        if hit(beam.ray(j as usize)) {
                            open &= !(1 << j);
                        }
                    }
                }
                if open == 0 {
                    work.flush();
                    return 0.;
                }
            }
        }
        for mesh in &self.meshes {
            let mut blocked = mesh.blocked(&beam, open, &mut work);
            if blocked == 0 {
                continue;
            }
            if mesh.opacity >= 1. {
                open &= !blocked;
                if open == 0 {
                    work.flush();
                    return 0.;
                }
            } else {
                translucent = true;
                while blocked != 0 {
                    through[blocked.trailing_zeros() as usize] *= 1. - mesh.opacity;
                    blocked &= blocked - 1;
                }
            }
        }
        if work.local > 0 {
            work.flush();
        }
        if slope <= 0. {
            return through[0];
        }
        if open == ALL && !translucent {
            return 1.;
        }
        let mut sum = 0.;
        let mut weight = 0.;
        for (i, &t) in through.iter().enumerate() {
            let w = n.dot(beam.ray(i)).max(0.);
            if open & (1 << i) != 0 {
                sum += w * t;
            }
            weight += w;
        }
        if weight > 0. { sum / weight } else { 0. }
    }
}

// Closest points of the finite ray and vertical axis segment. When the
// closest point lies beyond a cap, project that endpoint onto the ray.
fn capsule(p: Vec3, ray: Vec3, end: f32) -> bool {
    let r = CAPSULE_RADIUS;
    let horizontal = ray.x * ray.x + ray.z * ray.z;
    let mut t = (-(p.x * ray.x + p.z * ray.z) / horizontal.max(1e-20)).clamp(0., end);
    let y = p.y + t * ray.y;
    let cap = y.clamp(r, 2. - r);
    if cap != y {
        t = ((cap * ray.y - p.dot(ray)) / ray.length_squared()).clamp(0., end);
    }
    let q = p + t * ray;
    (q - Vec3::Y * q.y.clamp(r, 2. - r)).length_squared() < r * r
}

#[cfg(test)]
mod tests;
