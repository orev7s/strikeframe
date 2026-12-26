//! Geometry pass and surface effects for local 3D assets.
mod asset;
mod raster;
mod shadow;
mod texture;
pub(super) use asset::Cache;
pub use asset::{GlbFootprint, asset_info};
pub(super) use shadow::Shadows;

use super::*;
use asset::{Model, Vertex};
use glam::{EulerRot, Quat};

#[derive(Clone, Copy)]
struct Pose {
    translation: Vec3,
    center: Vec3,
    rotation: Quat,
    scale: f32,
}

impl Pose {
    fn new(model: &Model, b: &Brush<'_>) -> Self {
        let rotation = Quat::from_euler(
            EulerRot::YXZ,
            b.angle,
            b.l.pitch.at(b.t).to_radians(),
            b.l.roll.at(b.t).to_radians(),
        );
        Self {
            translation: b.pos,
            center: model.center,
            rotation,
            scale: b.r / model.half,
        }
    }
    fn transform(&self, v: Vertex) -> Vertex {
        Vertex {
            p: self.translation + self.rotation * ((v.p - self.center) * self.scale),
            n: self.rotation * v.n,
            ..v
        }
    }
}

struct Instance<'a> {
    brush: Brush<'a>,
    model: std::sync::Arc<Model>,
    pose: Pose,
    clip: Option<usize>,
    scene_time: f32,
    opacity: f32,
    mask: Option<canvas::Mask<'a>>,
    matte: Option<Vec<f32>>,
}

pub(super) fn geometry<'a>(
    c: &mut Canvas<'a>,
    plate: &'a Plate,
    scene: &'a Scene,
    time: f32,
    cache: &mut Cache,
    last_use: &HashMap<&str, usize>,
    masks: &mut HashMap<&'a str, Rc<Vec<f32>>>,
) -> Result<()> {
    let mut objects = Vec::new();
    let mut faces = 0;
    let mut textures_left = texture::MAX_RESIDENT;
    // Keep one decoded asset per path for this sample even if pressure from
    // other meshes evicts its source bytes from the warm cache.
    let mut models = HashMap::<PathBuf, Arc<Model>>::new();
    for l in &scene.layers {
        if l.kind != Kind::Mesh || !l.visible || time < l.start || time >= l.end() || l.force == 0.
        {
            continue;
        }
        let b = Brush::evaluate(l, time);
        let opacity = b.opacity();
        if opacity <= 0. || b.r <= 0. {
            continue;
        }
        let path = scene
            .base
            .join(l.path.as_ref().ok_or("mesh requires path")?);
        let model = if let Some(model) = models.get(&path) {
            model.clone()
        } else {
            let model = cache
                .get(&path, textures_left)
                .map_err(|e| format!("{} ({}): {e}", l.id, path.display()))?;
            textures_left = textures_left
                .checked_sub(model.texture_bytes())
                .ok_or_else(|| format!("{}: {}", l.id, texture::TOO_LARGE))?;
            models.insert(path, model.clone());
            model
        };
        faces += model.faces.len();
        if faces > 500_000 || objects.len() >= 16 {
            return Err(format!(
                "{}: maximum 16 active meshes and 500000 triangles per sample",
                l.id
            ));
        }
        let clip = model
            .motion
            .select(l)
            .map_err(|e| format!("{}: {e}", l.id))?;
        let pose = Pose::new(&model, &b);
        let mask = l.mask.as_deref().map(|name| canvas::Mask::Surface {
            ids: plate.object_ids(scene.bg == Backdrop::Blocky),
            id: match name.trim_start_matches('!') {
                "actor" => 1,
                "target" => 2,
                "cast" => 3,
                _ => 0,
            },
        });
        let matte = last_use
            .contains_key(l.id.as_str())
            .then(|| vec![0.; c.w * c.h]);
        objects.push(Instance {
            brush: b,
            model,
            pose,
            clip,
            scene_time: time,
            opacity,
            mask,
            matte,
        });
    }
    if objects.is_empty() {
        return Ok(());
    }
    raster::draw(c, &mut objects)?;
    for object in objects {
        let l = object.brush.l;
        if let Some(values) = object.matte {
            masks.insert(&l.id, Rc::new(values));
        }
        c.mask = object.mask;
        c.invert = l.mask.as_deref().is_some_and(|m| m.starts_with('!'));
        c.opacity = object.opacity;
        c.bias = l.bias + 0.012;
        c.blend = Blend::Add;
        let b = &object.brush;
        if l.spill > 0. {
            c.light(b.pos, b.accent, b.r * 2.6, l.spill);
        }
        sparks(c, &object.model, object.clip, b).map_err(|e| format!("{}: {e}", l.id))?;
        if c.over_budget() {
            return Err(format!("{}: mesh effects exceed raster work limit", l.id));
        }
    }
    c.mask = None;
    Ok(())
}

/// Deterministic area-weighted surface birth. The same barycentrics at two
/// nearby times give the launch velocity of the actual moving surface.
fn birth(model: &Model, rng: &mut Random) -> (usize, f32, f32) {
    let total = model.faces.last().unwrap().cumulative;
    let sample = f64::from(rng.next()) * total;
    let index = model.faces.partition_point(|f| f.cumulative <= sample);
    (index, rng.next().sqrt(), rng.next())
}
fn interpolate([a, b, c]: [Vertex; 3], u: f32, v: f32) -> Vertex {
    Vertex {
        p: a.p.lerp(b.p.lerp(c.p, v), u),
        n: a.n.lerp(b.n.lerp(c.n, v), u).normalize_or_zero(),
        rgb: a.rgb.lerp(b.rgb.lerp(c.rgb, v), u),
        uv: a.uv.lerp(b.uv.lerp(c.uv, v), u),
    }
}
fn sparks(c: &mut Canvas, model: &Model, clip: Option<usize>, b: &Brush<'_>) -> Result<()> {
    let l = b.l;
    for i in 0..l.count {
        let mut rng = Random(
            l.seed
                .wrapping_add((i as u64).wrapping_mul(0xd6e8feb86659fd93)),
        );
        let life = rng.range(0.22, 0.62).min(l.duration * 0.55);
        let start = (i as f32 + rng.next()) / l.count as f32 * (l.duration - life);
        let age = b.seconds - start;
        if !(0.0..life).contains(&age) {
            continue;
        }
        let earlier = Brush::evaluate(l, l.start + start);
        if earlier.r <= 0. {
            continue;
        }
        let (face, u, w) = birth(model, &mut rng);
        let point = |seconds: f32, brush: &Brush| -> Result<Vertex> {
            let vertices =
                model
                    .motion
                    .birth(clip, seconds * l.rate, face, model.faces[face].corners)?;
            Ok(Pose::new(model, brush).transform(interpolate(vertices, u, w)))
        };
        let v = point(start, &earlier)?;
        let dt = 0.003_f32.min(l.duration * 0.01);
        let next = point(start + dt, &Brush::evaluate(l, l.start + start + dt))?;
        let velocity = (next.p - v.p) / dt;
        let outward = v.n * rng.range(0.4, 1.) + Vec3::Y * 0.34;
        let launch = outward * l.speed + velocity.clamp_length_max(l.speed * 1.8) * 0.78;
        let path = |t: f32| {
            v.p + launch * ((1. - (-1.45 * t).exp()) / 1.45) - Vec3::Y * (0.5 * l.gravity * t * t)
        };
        let f = age / life;
        let fade = smooth(0., 0.06, f) * smooth(1., 0.4, f);
        let p = path(age);
        let tail = path((age - rng.range(0.023, 0.088)).max(0.));
        let size = b.width * rng.range(0.24, 0.86) * (1. - 0.46 * f);
        let color = b
            .accent
            .lerp(Vec3::splat(b.power), rng.next().powi(4) * 0.8)
            * rng.range(1.3, 4.);
        c.stroke(tail, p, [0., size], color, fade);
        c.dot(p, size * 1.2, color * 1.5, fade, false);
        c.dot(p, size * 5., color, fade * 0.14, true);
    }
    Ok(())
}

/// Per-pixel visible surface list. One node per mesh layer, after resolving
/// four subpixel depths and accounting for transmittance of closer objects.
#[derive(Default)]
pub(super) struct Geometry {
    heads: Vec<u32>,
    hits: Vec<Receiver>,
    // Parallel to hits, allocated only for active studio lighting.
    materials: Vec<MaterialHit>,
    edges: Vec<(Receiver, Response)>,
    rect: (usize, usize, usize, usize),
}
enum MaterialHit {
    Plane(Response),
    Edge { start: u32, end: u32 },
}
#[derive(Default, Clone, Copy)]
pub(super) struct Response {
    pub albedo: Vec3,
    pub roughness: f32,
    pub metallic: f32,
}
#[derive(Default, Clone, Copy)]
pub(super) struct Receiver {
    pub p: Vec3,
    pub n: Vec3,
    z: f32,
    pub coverage: f32,
    next: u32,
}
impl Geometry {
    pub(super) fn is_empty(&self) -> bool {
        self.heads.is_empty()
    }
    pub(super) fn bounds(&self) -> (usize, usize, usize, usize) {
        self.rect
    }
    fn indices(&self, i: usize) -> impl Iterator<Item = usize> {
        let mut head = self.heads.get(i).copied().unwrap_or(0);
        std::iter::from_fn(move || {
            if head == 0 {
                return None;
            }
            let index = head as usize - 1;
            head = self.hits[index].next;
            Some(index)
        })
    }
    pub(super) fn surfaces(&self, i: usize) -> impl Iterator<Item = &Receiver> {
        self.indices(i).map(|k| &self.hits[k])
    }
    pub(super) fn studio(&self, i: usize) -> impl Iterator<Item = (&Receiver, &Response)> {
        self.indices(i).flat_map(|k| {
            let (single, edges) = match &self.materials[k] {
                MaterialHit::Plane(response) => (Some((&self.hits[k], response)), 0..0),
                MaterialHit::Edge { start, end } => (None, *start as usize..*end as usize),
            };
            single
                .into_iter()
                .chain(self.edges[edges].iter().map(|(r, m)| (r, m)))
        })
    }
    #[inline]
    pub(super) fn transmission(&self, i: usize, z: f32) -> f32 {
        if self.heads.is_empty() {
            return 1.;
        }
        let mut t = 1.0_f32;
        for r in self.surfaces(i) {
            if r.z < z {
                t -= r.coverage
            }
        }
        t.max(0.)
    }
}
