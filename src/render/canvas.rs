use super::*;
pub(super) enum Mask<'a> {
    Surface { ids: &'a [u8], id: u8 },
    Layer(Rc<Vec<f32>>),
}
impl Mask<'_> {
    pub fn borrow(&self) -> MaskRef<'_> {
        match self {
            Self::Layer(v) => MaskRef::Layer(v),
            Self::Surface { ids, id } => MaskRef::Surface { ids, id: *id },
        }
    }
    #[inline]
    pub fn value(&self, i: usize) -> f32 {
        self.borrow().value(i)
    }
}

pub(super) enum MaskRef<'a> {
    Surface { ids: &'a [u8], id: u8 },
    Layer(&'a [f32]),
}
impl MaskRef<'_> {
    #[inline]
    pub fn value(&self, i: usize) -> f32 {
        match self {
            Self::Layer(values) => values[i],
            Self::Surface { ids, id } => {
                f32::from(if *id == 3 { ids[i] != 0 } else { ids[i] == *id })
            }
        }
    }
}

pub(super) struct Canvas<'a> {
    pub w: usize,
    pub h: usize,
    pub cam: &'a Camera,
    pub stage: Option<&'a Stage>,
    pub geometry: mesh::Geometry,
    pub studio: bool,
    pub shadows: Option<mesh::Shadows>,
    pub pix: Vec<Vec4>,
    pub blend: Blend,
    pub opacity: f32,
    pub bias: f32,
    pub mask: Option<Mask<'a>>,
    pub invert: bool,
    pub matte: Option<Vec<f32>>,
    work_left: std::cell::Cell<Option<usize>>,
}

impl<'a> Canvas<'a> {
    pub fn new(plate: &'a Plate) -> Self {
        let (w, h) = plate.size;
        Self {
            w: w as usize,
            h: h as usize,
            cam: &plate.cam,
            stage: plate.stage.as_ref(),
            geometry: mesh::Geometry::default(),
            studio: false,
            shadows: None,
            pix: plate.colors.clone(),
            blend: Blend::Add,
            opacity: 1.,
            bias: 0.,
            mask: None,
            invert: false,
            matte: None,
            // Count clipped bounding-box visits, including off-axis and large
            // emitters. Normal tiny fragments consume only a few pixels each.
            work_left: std::cell::Cell::new(Some(128 * (w * h).max(1_048_576) as usize)),
        }
    }
    #[inline(always)]
    pub fn project(&self, p: Vec3) -> Vec3 {
        Vec3::from_array(self.cam.project(p.to_array()))
    }
    /// Recover the eye from two projections without duplicating stage framing.
    pub fn eye(&self) -> Vec3 {
        let forward = Vec3::from(self.cam.forward());
        let p = self.project(Vec3::ZERO);
        let offset = (p - self.project(p.z * forward)) * 2. / self.ppu(p.z);
        -(p.z * forward + offset.x * Vec3::from(self.cam.right())
            - offset.y * Vec3::from(self.cam.up()))
    }
    #[inline(always)]
    pub fn ppu(&self, z: f32) -> f32 {
        self.cam.pixels_per_unit(z)
    }
    pub fn basis(&self, plane: Plane) -> (Vec3, Vec3) {
        match plane {
            Plane::Ground => (Vec3::X, Vec3::Z),
            Plane::Vertical => (Vec3::X, Vec3::Y),
            Plane::Face => (
                Vec3::from_array(self.cam.right()),
                Vec3::from_array(self.cam.up()),
            ),
        }
    }
    pub fn over_budget(&self) -> bool {
        self.work_left.get().is_none()
    }

    /// Clip bounding boxes before fragment generation, including off-screen emitters.
    #[inline]
    pub fn bounds(&self, a: Vec2, b: Vec2) -> (usize, usize, usize, usize) {
        let rect = (
            (a.x.floor() as usize).min(self.w),
            (a.y.floor() as usize).min(self.h),
            (b.x.ceil() as usize).min(self.w),
            (b.y.ceil() as usize).min(self.h),
        );
        let visits = rect.2.saturating_sub(rect.0) * rect.3.saturating_sub(rect.1);
        self.work_left.set(
            self.work_left
                .get()
                .and_then(|left| left.checked_sub(visits)),
        );
        if self.over_budget() {
            (0, 0, 0, 0)
        } else {
            rect
        }
    }
    #[inline(always)]
    pub fn coverage(&self, i: usize, z: f32) -> f32 {
        if self.stage.is_some_and(|s| s.depth[i] + self.bias < z) {
            return 0.;
        }
        self.masked_opacity(i) * self.geometry.transmission(i, z - self.bias)
    }
    #[inline(always)]
    fn masked_opacity(&self, i: usize) -> f32 {
        let mask = match &self.mask {
            None => return self.opacity,
            Some(mask) => mask.value(i),
        };
        self.opacity * if self.invert { 1. - mask } else { mask }
    }
    /// Blend in scene-linear light. RGB remains premultiplied until final output.
    #[inline]
    pub fn put(&mut self, i: usize, z: f32, color: Vec3, alpha: f32) {
        if alpha <= 0. || z < 0.05 {
            return;
        }
        self.blend_pixel(i, color, alpha * self.coverage(i, z))
    }
    /// For batches that have already passed the near, depth and mask tests.
    #[inline]
    pub fn blend_pixel(&mut self, i: usize, color: Vec3, coverage: f32) {
        let a = coverage.clamp(0., 1.);
        if a <= 0. {
            return;
        }
        let old = self.pix[i];
        let dst = old.truncate();
        let out = match self.blend {
            Blend::Add => dst + color * a,
            Blend::Over => dst.lerp(color, a),
            Blend::Screen => dst + (Vec3::ONE - dst.min(Vec3::ONE)) * color * a,
            Blend::Multiply => dst.lerp(dst * color, a),
        };
        // Only source-over deposits opacity. Emission is independent of
        // coverage until the final straight-alpha conversion.
        let cover = if self.blend == Blend::Over {
            old.w + a * (1. - old.w)
        } else {
            old.w
        };
        self.pix[i] = out.extend(cover);
        if let Some(m) = &mut self.matte {
            m[i] += a * (1. - m[i]);
        }
    }
    pub fn dot(&mut self, p: Vec3, r: f32, color: Vec3, alpha: f32, soft: bool) {
        let c = self.project(p);
        if c.z < 0.1 || r <= 0. || alpha <= 0. {
            return;
        }
        let rad = (r * self.ppu(c.z)).min(self.w.max(self.h) as f32 * 4.);
        let reach = rad + 0.65;
        let (x0, y0, x1, y1) = self.bounds(c.truncate() - reach, c.truncate() + reach);
        let scale = if soft {
            (rad / 0.75).min(1.)
        } else {
            (rad * 1.8).min(1.)
        };
        let inv = 1. / (reach * reach);
        for y in y0..y1 {
            let v = (y as f32 + 0.5 - c.y).powi(2);
            for x in x0..x1 {
                let d2 = (x as f32 + 0.5 - c.x).powi(2) + v;
                if d2 > reach * reach {
                    continue;
                }
                let weight = if soft {
                    (1. - d2 * inv).powi(3)
                } else {
                    (rad + 0.5 - d2.sqrt()).clamp(0., 1.)
                };
                self.put(y * self.w + x, c.z, color, alpha * weight * scale);
            }
        }
    }
    /// Analytically antialiased, tapered capsule stroke, clipped one scan line at a time.
    pub fn stroke(&mut self, from: Vec3, to: Vec3, radii: [f32; 2], color: Vec3, alpha: f32) {
        if alpha <= 0. || radii[0].max(radii[1]) <= 0. {
            return;
        }
        let mut a = self.project(from);
        let mut b = self.project(to);
        if a.z < 0.1 || b.z < 0.1 {
            return;
        }
        let mut ra = radii[0] * self.ppu(a.z);
        let mut rb = radii[1] * self.ppu(b.z);
        if a.y > b.y {
            std::mem::swap(&mut a, &mut b);
            std::mem::swap(&mut ra, &mut rb);
        }
        let v = b - a;
        let length2 = v.truncate().length_squared().max(1e-7);
        let e = ra.max(rb) + 0.65;
        let (x0, y0, x1, y1) = self.bounds(
            a.truncate().min(b.truncate()) - e,
            a.truncate().max(b.truncate()) + e,
        );
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let inv = 1. / length2;
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - a.y;
            let (mut lo, mut hi) = (x0, x1);
            if v.y > 2. * e {
                let u = a.x + v.x * ((dy - e) / v.y).clamp(0., 1.);
                let w = a.x + v.x * ((dy + e) / v.y).clamp(0., 1.);
                lo = lo.max((u.min(w) - e).floor() as usize);
                hi = hi.min((u.max(w) + e).ceil() as usize);
            }
            for x in lo..hi {
                let dx = x as f32 + 0.5 - a.x;
                let t = ((dx * v.x + dy * v.y) * inv).clamp(0., 1.);
                let d2 = (dx - t * v.x).powi(2) + (dy - t * v.y).powi(2);
                let radius = ra + (rb - ra) * t;
                if d2 > (radius + 0.6).powi(2) {
                    continue;
                }
                let aaf = (radius + 0.5 - d2.sqrt()).clamp(0., 1.).min(2. * radius);
                let z = (a.z * b.z) / (b.z - v.z * t);
                self.put(y * self.w + x, z, color, alpha * aaf)
            }
        }
    }
    pub fn line(&mut self, a: Vec3, b: Vec3, width: f32, color: Vec3, alpha: f32) {
        self.stroke(a, b, [0.5 * width; 2], color, alpha);
    }
    pub fn tri(&mut self, world: [Vec3; 3], colors: [Vec3; 3], opacity: f32) {
        let [a, b, c] = world.map(|p| self.project(p));
        if a.z.min(b.z).min(c.z) < 0.1 {
            return;
        }
        let (x0, y0, x1, y1) = self.bounds(a.min(b).min(c).truncate(), a.max(b).max(c).truncate());
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let d = (b - a).truncate();
        let f = (c - a).truncate();
        let det = d.perp_dot(f);
        if det.abs() < 1e-5 {
            return;
        }
        let u = vec2(f.y, -f.x) / det;
        let v = vec2(-d.y, d.x) / det;
        for y in y0..y1 {
            for x in x0..x1 {
                let p = vec2(x as f32 + 0.5, y as f32 + 0.5) - a.truncate();
                let m = p.dot(u);
                let n = p.dot(v);
                let l = 1. - m - n;
                if m < 0. || n < 0. || l < 0. {
                    continue;
                }
                // Screen-space barycentrics interpolate reciprocal depth.
                let weights = vec3(l, m, n) / vec3(a.z, b.z, c.z);
                let depth = weights.element_sum().recip();
                let color = colors[0] * weights.x + colors[1] * weights.y + colors[2] * weights.z;
                self.put(y * self.w + x, depth, color * depth, opacity)
            }
        }
    }
    /// Paint a billboard in local coordinates, independent of output scale.
    pub fn quad<F>(&mut self, center: Vec3, r: Vec2, angle: f32, mut sample: F)
    where
        F: FnMut(f32, f32) -> (Vec3, f32),
    {
        self.quad_pixels(center, r, angle, [-1., -1., 1., 1.], |c, i, z, uv| {
            let (rgb, a) = sample(uv.x, uv.y);
            c.put(i, z, rgb, a);
        });
    }
    /// Clip the walk to a local rectangle while keeping the original origin
    /// and pixel-center math. The visitor can batch samples before blending.
    pub fn quad_pixels(
        &mut self,
        center: Vec3,
        r: Vec2,
        angle: f32,
        clip: [f32; 4],
        mut visit: impl FnMut(&mut Self, usize, f32, Vec2),
    ) {
        let c = self.project(center);
        if c.z < 0.1 || r.min_element() <= 0. {
            return;
        }
        let scale = r * self.ppu(c.z);
        let (s, k) = angle.sin_cos();
        let u = vec2(k, s);
        let v = vec2(-s, k);
        let [left, bottom, right, top] = clip;
        let (origin, extent) = if clip == [-1., -1., 1., 1.] {
            (c.truncate(), u.abs() * scale.x + v.abs() * scale.y)
        } else {
            let lo = vec2(left, bottom);
            let hi = vec2(right, top);
            let offset = (hi + lo) * 0.5 * scale;
            let half = (hi - lo) * 0.5 * scale;
            let mid = c.truncate() + (u * offset.x + v * offset.y) * vec2(1., -1.);
            (mid, u.abs() * half.x + v.abs() * half.y + 1.)
        };
        let (x0, y0, x1, y1) = self.bounds(origin - extent, origin + extent);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let iu = u / scale.x;
        let iv = v / scale.y;
        for y in y0..y1 {
            for x in x0..x1 {
                let xy = vec2(x as f32 + 0.5 - c.x, c.y - y as f32 - 0.5);
                let (u, v) = (xy.dot(iu), xy.dot(iv));
                if u < left || u > right || v < bottom || v > top {
                    continue;
                }
                visit(self, y * self.w + x, c.z, vec2(u, v));
            }
        }
    }
    /// Real stage positions and normals let contact lights wrap around silhouettes.
    pub fn light(&mut self, at: Vec3, color: Vec3, radius: f32, power: f32) {
        if self.stage.is_none() && self.geometry.is_empty() {
            return;
        }
        if radius < 0.0001 || power <= 0. {
            return;
        }
        let c = self.project(at);
        if c.z < 0.1 {
            return;
        }
        let r = radius * self.ppu((c.z - radius).max(0.01));
        let (x0, y0, x1, y1) = self.bounds(c.truncate() - r, c.truncate() + r);
        let r2 = radius * radius;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y * self.w + x;
                let illuminate = |point: Vec3, n: Vec3, floor: bool| {
                    let dir = at - point;
                    let d2 = dir.length_squared();
                    if d2 > r2 {
                        return 0.;
                    }
                    let s = d2 / r2;
                    let toward = (n.dot(dir) / (d2 + 0.001).sqrt()).max(0.);
                    let contact = if floor {
                        0.035 + 0.38 * toward
                    } else {
                        let edge = (1. - n.dot(Vec3::from_array(self.cam.forward())).abs()).max(0.);
                        0.10 + 0.56 * toward + 0.95 * edge.powi(3)
                    };
                    power * (1. - s).powi(2) * contact / (1. + 16. * s)
                };
                let mut f = 0.;
                let mut behind = 1.;
                for hit in self.geometry.surfaces(i) {
                    f += hit.coverage * illuminate(hit.p, hit.n, false);
                    behind -= hit.coverage;
                }
                if let Some(stage) = self.stage
                    && behind > 0.
                {
                    f += behind
                        * illuminate(
                            Vec3::from_array(stage.world[i]),
                            Vec3::from_array(stage.normal[i]),
                            stage.object[i] == 0,
                        )
                }
                if f == 0. {
                    continue;
                }
                let light = color * (f * self.masked_opacity(i));
                self.pix[i] += light.extend(0.);
                if let Some(m) = &mut self.matte {
                    m[i] = m[i].max(light.max_element().min(1.))
                }
            }
        }
    }

    pub fn warp(&mut self, p: Vec3, radius: f32, width: f32, strength: f32, bubble: bool) {
        if strength.abs() < 0.00001 || radius < 0.001 {
            return;
        }
        let c = self.project(p);
        if c.z < 0.1 {
            return;
        }
        let r = radius * self.ppu(c.z);
        let a = (width * self.ppu(c.z)).max(1.);
        let rr = if bubble { r } else { r + a };
        let (x0, y0, x1, y1) = self.bounds(c.truncate() - rr, c.truncate() + rr);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // Sample the unchanged source while writing a local tile. Refraction
        // may reach outside the tile, so the entire source remains readable.
        let mut tile = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            for x in x0..x1 {
                let coord = vec2(x as f32, y as f32);
                let delta = coord + 0.5 - c.truncate();
                let dist = delta.length();
                let f = if bubble {
                    let t = (dist / r).clamp(0., 1.);
                    (1. - t * t).powi(2)
                } else {
                    (1. - ((dist - r) / a).powi(2)).max(0.).powi(2)
                };
                let i = y * self.w + x;
                let cover = f * self.coverage(i, c.z);
                if cover < 0.001 {
                    tile.push(self.pix[i]);
                    continue;
                }
                let xy = coord - delta * (strength * cover);
                tile.push(sample4(&self.pix, self.w, self.h, xy));
                if let Some(m) = &mut self.matte {
                    m[i] += cover * (1. - m[i]);
                }
            }
        }
        for (y, row) in (y0..y1).zip(tile.chunks_exact(x1 - x0)) {
            self.pix[y * self.w + x0..y * self.w + x1].copy_from_slice(row);
        }
    }
}

#[inline]
pub fn sample4(pix: &[Vec4], w: usize, h: usize, p: Vec2) -> Vec4 {
    let p = p.clamp(Vec2::ZERO, vec2((w - 1) as f32, (h - 1) as f32));
    let x = p.x as usize;
    let y = p.y as usize;
    let n = (x + 1).min(w - 1);
    let m = (y + 1).min(h - 1);
    let fx = p.x - x as f32;
    pix[y * w + x]
        .lerp(pix[y * w + n], fx)
        .lerp(pix[m * w + x].lerp(pix[m * w + n], fx), p.y - y as f32)
}
