//! Conservative footprints. Perspective division is monotone on every edge
//! that stays in front of the eye, so projecting just the corners suffices.
use super::*;

#[derive(Clone, Copy)]
struct Rect(Vec2, Vec2);

impl Rect {
    const EMPTY: Self = Self(Vec2::INFINITY, Vec2::NEG_INFINITY);
    const FULL: Self = Self(Vec2::ZERO, Vec2::INFINITY);

    fn union(self, other: Self) -> Self {
        Self(self.0.min(other.0), self.1.max(other.1))
    }

    fn intersect(self, other: Self) -> Self {
        let r = Self(self.0.max(other.0), self.1.min(other.1));
        if r.0.cmpgt(r.1).any() { Self::EMPTY } else { r }
    }

    fn project(c: &Canvas, lo: Vec3, hi: Vec3) -> Self {
        if lo.cmpgt(hi).any() {
            return Self::EMPTY;
        }
        let mut rect = Self::EMPTY;
        let mut near = f32::INFINITY;
        let mut far = f32::NEG_INFINITY;
        for x in [lo.x, hi.x] {
            for y in [lo.y, hi.y] {
                for z in [lo.z, hi.z] {
                    let p = c.project(vec3(x, y, z));
                    near = near.min(p.z);
                    far = far.max(p.z);
                    rect = rect.union(Self(p.truncate() - 1., p.truncate() + 1.));
                }
            }
        }
        if far < 0.05 {
            Self::EMPTY
        } else if near < 0.05 {
            Self::FULL
        } else {
            rect
        }
    }
}

impl Lamp {
    // Intersect the sphere of influence with the beam. A cone's extremum
    // along a coordinate is on its axis-facing cap, edge or tip.
    fn world_bounds(&self) -> (Vec3, Vec3) {
        if self.kind == LightType::Sun {
            return (Vec3::NEG_INFINITY, Vec3::INFINITY);
        }
        let radius = self.range_sq.sqrt();
        if self.kind != LightType::Spot {
            return (self.source - radius, self.source + radius);
        }
        let bound = |v: f32| {
            if v >= self.outer {
                radius
            } else {
                let rim = ((1. - self.outer * self.outer) * (1. - v * v).max(0.)).sqrt();
                radius * (v * self.outer + rim).max(0.)
            }
        };
        (
            self.source - self.axis.map(bound),
            self.source + (-self.axis).map(bound),
        )
    }

    pub(super) fn bounds(&self, c: &Canvas) -> (usize, usize, usize, usize) {
        let (lo, hi) = self.world_bounds();
        let mut region = Rect::EMPTY;
        let sun = self.kind == LightType::Sun;
        if !c.geometry.is_empty() {
            let (x0, y0, x1, y1) = c.geometry.bounds();
            region = Rect(vec2(x0 as f32, y0 as f32), vec2(x1 as f32, y1 as f32));
            if !sun {
                region = region.intersect(Rect::project(c, lo, hi));
            }
        }
        if c.stage.is_some() {
            if sun {
                region = Rect::FULL;
            } else if lo.y <= 0. && hi.y >= 0. {
                // The horizontal slice is often much smaller than the volume.
                let radius = (self.range_sq - self.source.y * self.source.y)
                    .max(0.)
                    .sqrt();
                let center = self.source.with_y(0.);
                let half = vec3(radius, 0., radius);
                region = region.union(Rect::project(
                    c,
                    lo.max(center - half),
                    hi.min(center + half),
                ));
            }
        }
        // Surface masks remain camera stencils even on transparent exports.
        // Bound both stage rigs conservatively around their foot anchors.
        let mut mask_bounds = Rect::EMPTY;
        let mask_id = match c.mask {
            Some(canvas::Mask::Surface { id, .. }) if !c.invert => id,
            Some(canvas::Mask::Surface { id: 0, .. }) => 3,
            _ => 0,
        };
        for (id, foot) in [(1, strike_stage::ACTOR), (2, strike_stage::TARGET)] {
            let center = Vec3::from(foot) + Vec3::Y;
            let half = vec3(0.85, 1.01, 0.85);
            if c.stage.is_some() && !sun {
                region = region.union(Rect::project(
                    c,
                    lo.max(center - half),
                    hi.min(center + half),
                ));
            }
            if mask_id == id || mask_id == 3 {
                mask_bounds = mask_bounds.union(Rect::project(c, center - half, center + half));
            }
        }
        if mask_id != 0 {
            region = region.intersect(mask_bounds);
        }
        c.bounds(region.0, region.1)
    }
}
