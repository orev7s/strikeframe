//! One bounded, stackless visibility tree per posed layer. A hit with any
//! face accounts for this layer once, even for a closed or concave shell.
use super::{ALL, DISK, Work};
use glam::{BVec3, Vec3, Vec4};

type Triangle = [Vec3; 3];
const LEAF: usize = 4;

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub lo: Vec3,
    pub hi: Vec3,
}

// A disk of directions sharing one origin. Traverse once per receiver, not
// once per tap. Projective edge tests produce an occlusion mask directly.
pub(super) struct Beam {
    p: Vec3,
    dir: Vec3,
    u: Vec3,
    v: Vec3,
    end: f32,
    inv_hi: Vec3,
    inv_lo: Vec3,
    hi_pos: BVec3,
    lo_pos: BVec3,
}

impl Beam {
    pub fn new(p: Vec3, dir: Vec3, end: f32, slope: f32) -> Self {
        // Rotate the XZ disk from +Y to dir. Stay continuous across
        // zenith. Only the antipode needs a second chart.
        let u = if dir.y < -0.9999 {
            dir.cross(Vec3::Z).normalize()
        } else {
            Vec3::X - (dir + Vec3::Y) * (dir.x / (1. + dir.y))
        } * slope;
        let v = dir.cross(u);
        let radius = (u * u + v * v).map(f32::sqrt);
        // Avoid 0 * infinity when a vertical ray starts exactly on a slab.
        let reciprocal = |d: Vec3| d.recip().clamp(Vec3::splat(-1e30), Vec3::splat(1e30));
        let inv_lo = reciprocal(dir - radius);
        let inv_hi = reciprocal(dir + radius);
        Self {
            p,
            dir,
            u,
            v,
            end,
            inv_hi,
            inv_lo,
            hi_pos: inv_hi.cmpgt(Vec3::ZERO),
            lo_pos: inv_lo.cmpgt(Vec3::ZERO),
        }
    }

    #[inline]
    pub fn ray(&self, index: usize) -> Vec3 {
        // Unnormalized so every ray ends on the emitter plane.
        let (x, y) = DISK.taps[index];
        self.dir + x * self.u + y * self.v
    }

    #[inline]
    pub fn intersects(&self, bounds: Bounds) -> bool {
        // Clip the entire bundle against the box. At time t >= 0, each
        // slab requires p + t*dir_hi >= lo and p + t*dir_lo <= hi.
        let a = (bounds.lo - self.p) * self.inv_hi;
        let b = (bounds.hi - self.p) * self.inv_lo;
        let near =
            Vec3::select(self.hi_pos, a, Vec3::ZERO).max(Vec3::select(self.lo_pos, Vec3::ZERO, b));
        let far = Vec3::select(self.hi_pos, Vec3::INFINITY, a).min(Vec3::select(
            self.lo_pos,
            b,
            Vec3::INFINITY,
        ));
        near.max_element().max(0.) <= far.min_element().min(self.end)
    }

    #[inline]
    fn half_plane(&self, normal: Vec3, offset: f32) -> u32 {
        let c = normal.dot(self.dir) - offset;
        let x = normal.dot(self.u);
        let y = normal.dot(self.v);
        // A line outside the disk accepts or rejects all taps at once.
        if c * c >= x * x + y * y {
            return if c >= 0. { ALL } else { 0 };
        }
        let mut mask = 0;
        for (i, &(dx, dy)) in DISK.groups.iter().enumerate() {
            let keep = dx * x + dy * y + Vec4::splat(c);
            mask |= keep.cmpge(Vec4::ZERO).bitmask() << (i * 4);
        }
        mask
    }

    #[inline]
    fn hits(&self, [a, b, c]: Triangle) -> u32 {
        // Each edge and the origin define a half-space. Pick the side
        // containing the opposite vertex, independent of face winding.
        let a = a - self.p;
        let b = b - self.p;
        let c = c - self.p;
        let normal = (b - a).cross(c - a);
        let depth = a.dot(normal);
        if depth == 0. {
            return 0;
        }
        let sign = depth.signum();
        let mut mask = self.half_plane(sign * b.cross(c), 0.);
        if mask != 0 {
            mask &= self.half_plane(sign * c.cross(a), 0.);
        }
        if mask != 0 {
            mask &= self.half_plane(sign * a.cross(b), 0.);
        }
        if mask != 0 && self.end.is_finite() {
            // Intersection time depth / dot(ray, normal) must be <= end.
            mask &= self.half_plane(sign * normal, depth.abs() / self.end);
        }
        mask
    }
}

struct Node {
    bounds: Bounds,
    skip: u32,
    start: u32,
    count: u32,
}

pub(super) struct Tree {
    nodes: Vec<Node>,
    faces: Vec<Triangle>,
    pub opacity: f32,
}

impl Tree {
    pub fn build(mut faces: Vec<Triangle>, opacity: f32) -> Self {
        // Median partitioning bounds depth, even for coincident centroids.
        let leaves = faces.len().div_ceil(LEAF).next_power_of_two();
        let mut nodes = Vec::with_capacity(2 * leaves - 1);
        Self::split(&mut nodes, &mut faces, 0);
        Self {
            nodes,
            faces,
            opacity,
        }
    }

    fn split(nodes: &mut Vec<Node>, faces: &mut [Triangle], start: usize) {
        let mut lo = Vec3::INFINITY;
        let mut hi = Vec3::NEG_INFINITY;
        for &[a, b, c] in faces.iter() {
            lo = lo.min(a.min(b).min(c));
            hi = hi.max(a.max(b).max(c));
        }
        let index = nodes.len();
        // Include exact edge and vertex rays when the slab is flat or
        // parallel to a coordinate axis; avoid a zero far bound at a seam.
        let pad = lo.abs().max(hi.abs()).max(Vec3::ONE) * (4. * f32::EPSILON);
        nodes.push(Node {
            bounds: Bounds {
                lo: lo - pad,
                hi: hi + pad,
            },
            skip: 0,
            start: start as u32,
            count: 0,
        });
        if faces.len() <= LEAF {
            nodes[index].count = faces.len() as u32;
        } else {
            let axis = (hi - lo).max_position();
            let mid = faces.len() / 2;
            let key = |[a, b, c]: &Triangle| a[axis] + b[axis] + c[axis];
            faces.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
            let (left, right) = faces.split_at_mut(mid);
            Self::split(nodes, left, start);
            Self::split(nodes, right, start + mid);
        }
        nodes[index].skip = nodes.len() as u32;
    }

    pub fn blocked(&self, beam: &Beam, open: u32, work: &mut Work<'_>) -> u32 {
        if !beam.intersects(self.nodes[0].bounds) {
            return 0;
        }
        let mut index = usize::from(self.nodes[0].count == 0);
        let mut mask = 0;
        work.local += index;
        while index < self.nodes.len() {
            let node = &self.nodes[index];
            work.local += 1;
            if work.local >= 4096 && work.flush() {
                return 0;
            }
            if !beam.intersects(node.bounds) {
                index = node.skip as usize;
                continue;
            }
            if node.count != 0 {
                let start = node.start as usize;
                for &tri in &self.faces[start..start + node.count as usize] {
                    work.local += 2;
                    mask |= beam.hits(tri);
                    if mask & open == open {
                        return open;
                    }
                }
            }
            index += 1;
        }
        mask & open
    }
}
