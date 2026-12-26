//! Immutable, bounded triangle soup. Animated GLBs retain node-local vertices.
//! Static assets bake their transforms once at load time.
use super::texture::{self, Image, Texture};
use crate::scene::Result;
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

mod glb;
pub use glb::GlbFootprint;
pub(super) use glb::animation::Motion;
mod obj;

const MAX_BYTES: u64 = 32 << 20;
const MAX_FACES: usize = 250_000;
const MAX_VERTICES: usize = 750_000;
const MAX_PARTS: usize = 4096;

#[derive(Clone, Copy)]
pub(super) struct Material {
    pub base: Vec3,
    pub texture: Option<Texture>,
    pub emission: Vec3,
    pub metallic: f32,
    pub roughness: f32,
    pub two_sided: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Vertex {
    pub p: Vec3,
    pub n: Vec3,
    pub rgb: Vec3,
    pub uv: Vec2,
}

impl Vertex {
    fn validate(self) -> Result<Self> {
        if !self.uv.is_finite() || self.uv.abs().max_element() > 1e8 {
            return Err("expected finite TEXCOORD_0 within ±1e8".into());
        }
        if !self.p.is_finite()
            || self.p.abs().max_element() > 1e8
            || !self.n.is_finite()
            || !self.rgb.is_finite()
            || self.rgb.min_element() < 0.
            || self.rgb.max_element() > 1.
        {
            return Err(
                "invalid vertex, expected finite coordinates within ±1e8 and RGB in 0..1".into(),
            );
        }
        Ok(self)
    }
}

pub(super) struct Face {
    pub corners: [Vertex; 3],
    pub material: usize,
    pub cumulative: f64,
}

#[derive(Default)]
pub(super) struct Model {
    pub faces: Vec<Face>,
    pub motion: Motion,
    pub materials: Vec<Material>,
    pub images: Vec<Image>,
    pub center: Vec3,
    pub half: f32,
    vertices: usize,
    attempted: usize,
    parts: Vec<(String, usize)>,
}

impl Model {
    pub fn texture_bytes(&self) -> usize {
        self.images.iter().map(Image::bytes).sum()
    }

    fn part(&mut self, name: &str, first: usize) -> Result<()> {
        if self.parts.len() >= MAX_PARTS || name.len() > 1024 {
            return Err("maximum 4096 parts and 1024 bytes per part name".into());
        }
        if self.faces.len() > first {
            self.parts.push((name.to_owned(), self.faces.len() - first));
        }
        Ok(())
    }

    fn triangle(&mut self, mut corners: [Vertex; 3], material: usize) -> Result<()> {
        self.attempted += 1;
        if self.attempted > MAX_FACES {
            return Err(format!("over {MAX_FACES} triangles after instancing"));
        }
        let [a, b, c] = corners.map(|v| v.p);
        let cross = (b - a).cross(c - a);
        let area = cross.length();
        if area <= 1e-16 {
            return Ok(());
        }
        for v in &mut corners {
            if v.n == Vec3::ZERO {
                v.n = cross / area;
            }
        }
        // Twice area is sufficient for a normalized sampling distribution.
        let cumulative = self.faces.last().map_or(0., |f| f.cumulative) + f64::from(area);
        self.faces.push(Face {
            corners,
            material,
            cumulative,
        });
        Ok(())
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        if let Some(bounds) = self.motion.rest_bounds {
            return bounds;
        }
        self.faces
            .iter()
            .flat_map(|f| &f.corners)
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v.p), hi.max(v.p))
            })
    }

    fn read(path: &Path, size: u64) -> Result<Vec<u8>> {
        if size > MAX_BYTES {
            return Err("mesh exceeds 32 MiB".into());
        }
        let mut data = Vec::with_capacity(size as usize);
        fs::File::open(path)
            .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut data))
            .map_err(|e| e.to_string())?;
        if data.len() as u64 != size {
            return Err("mesh changed during read. Retry with a stable file".into());
        }
        Ok(data)
    }

    fn parse(path: &Path, data: &[u8], texture_limit: usize) -> Result<Self> {
        let mut model = match extension(path).as_str() {
            "glb" => glb::parse(data, texture_limit)?,
            "obj" => obj::parse(std::str::from_utf8(data).map_err(|_| "OBJ must be UTF-8 text")?)?,
            _ => return Err("expected .glb or .obj mesh".into()),
        };
        if model.faces.is_empty() {
            return Err("no non-degenerate triangles in the selected scene".into());
        }
        let (lo, hi) = model.bounds();
        model.center = (lo + hi) * 0.5;
        model.half = (hi - lo).max_element() * 0.5;
        Ok(model)
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

#[derive(PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
    #[cfg(unix)]
    change: (u64, i64, i64),
}

fn stamp(path: &Path) -> Result<Stamp> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("expected a regular file".into());
    }
    Ok(Stamp {
        len: meta.len(),
        modified: meta.modified().ok(),
        #[cfg(unix)]
        change: (meta.ino(), meta.ctime(), meta.ctime_nsec()),
    })
}

/// Inspect a local binary glTF or Wavefront OBJ using the render loader.
pub fn asset_info(path: &Path) -> Result<Value> {
    let (meta, m) = (|| -> Result<_> {
        let meta = stamp(path)?;
        let model = Model::parse(path, &Model::read(path, meta.len)?, texture::MAX_RESIDENT)?;
        Ok((meta, model))
    })()
    .map_err(|e| format!("{}: {e}", path.display()))?;
    let (lo, hi) = m.bounds();
    let parts: Vec<_> = m
        .parts
        .iter()
        .take(32)
        .map(|(name, n)| json!({"name":name.chars().take(80).collect::<String>(),"triangles":n}))
        .collect();
    let mut result = json!({
        "path":path,"format":extension(path),"bytes":meta.len,"vertices":m.vertices,
        "triangles":m.faces.len(),"degenerate":m.attempted-m.faces.len(),
        "materials":m.faces.iter().map(|f|f.material).collect::<std::collections::HashSet<_>>().len(),
        "parts":parts,"part_count":m.parts.len(),
        "bounds":[lo.to_array(),hi.to_array()],"center":m.center.to_array(),
        "radius_1_scale":1./m.half,
        "hint":"radius=1 centers the mesh and fits its longest axis to 2 world units"
    });
    if m.motion.rest_bounds.is_some() {
        result["clips"] = m.motion.info();
        result["hint"] = json!(
            "radius fits the rest pose. First clip plays from at and holds. Set clip by zero-based index, exact name or off. See fx spec mesh.rate"
        );
    }
    if !m.images.is_empty() {
        let sizes: Vec<_> = m
            .images
            .iter()
            .take(32)
            .map(|i| [i.width, i.height])
            .collect();
        result["textures"] = json!({
            "images": m.images.len(), "sizes": sizes, "decoded_bytes": m.texture_bytes(),
            "triangles": m.faces.iter().filter(|f| m.materials[f.material].texture.is_some()).count(),
            "profile": "opaque PNG base color, sRGB, TEXCOORD_0, nearest/linear without mipmaps"
        });
    }
    Ok(result)
}

struct Entry {
    stamp: Stamp,
    model: Arc<Model>,
    recent: Option<Vec<u8>>,
    frame: u64,
}

/// A file can be rewritten several times in one filesystem clock tick.
/// Confirm the bytes of recently-written files until their timestamp has
/// settled. Never decode or re-read across shutter samples of one frame.
#[derive(Default)]
pub(in crate::render) struct Cache {
    entries: HashMap<PathBuf, Entry>,
    frame: u64,
}
impl Cache {
    pub(in crate::render) fn begin_frame(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }
    pub(super) fn get(&mut self, path: &Path, textures_left: usize) -> Result<Arc<Model>> {
        let cached = self.entries.get_mut(path);
        if let Some(entry) = cached.as_ref()
            && entry.frame == self.frame
        {
            return Ok(entry.model.clone());
        }
        let meta = stamp(path)?;
        let fresh = meta
            .modified
            .and_then(|t| t.elapsed().ok())
            .is_none_or(|age| age.as_secs() < 3);
        let mut read = None;
        if let Some(entry) = cached
            && entry.stamp == meta
        {
            let unchanged = match &entry.recent {
                Some(old) => {
                    let data = Model::read(path, meta.len)?;
                    let same = &data == old;
                    read = Some(data);
                    same
                }
                None => true,
            };
            if unchanged {
                if !fresh {
                    entry.recent = None
                }
                entry.frame = self.frame;
                return Ok(entry.model.clone());
            }
        }
        self.entries.remove(path);
        let data = match read {
            Some(data) => data,
            None => Model::read(path, meta.len)?,
        };
        // Reclaim idle textures before decoding a potentially full-size GLB.
        // Live instances already count against textures_left in geometry().
        let idle = self
            .entries
            .values()
            .filter(|e| Arc::strong_count(&e.model) == 1)
            .map(|e| e.model.texture_bytes())
            .sum::<usize>();
        if idle > textures_left.saturating_sub(texture::MAX_PIXELS * 4) {
            self.entries
                .retain(|_, e| e.model.images.is_empty() || Arc::strong_count(&e.model) > 1);
        }
        let model = Arc::new(Model::parse(path, &data, textures_left)?);
        let recent = fresh.then_some(data);
        let bytes = self
            .entries
            .values()
            .filter_map(|e| e.recent.as_ref())
            .map(Vec::len)
            .sum::<usize>()
            + recent.as_ref().map_or(0, Vec::len);
        if self.entries.len() >= 16
            || bytes > 64 << 20
            || self
                .entries
                .values()
                .map(|e| e.model.faces.len())
                .sum::<usize>()
                + model.faces.len()
                > 500_000
        {
            self.entries.clear();
        }
        self.entries.insert(
            path.to_owned(),
            Entry {
                stamp: meta,
                model: model.clone(),
                recent,
                frame: self.frame,
            },
        );
        Ok(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{
        Random,
        mesh::{birth, interpolate},
    };

    #[test]
    fn surface_sampling_follows_true_face_areas() {
        let model =
            obj::parse("v 0 0 0\nv 1 0 0\nv 0 1 0\nv 3 0 1\nv 0 1 1\nv 0 0 1\nf 1 2 3\nf 4 5 6")
                .unwrap();
        let mut rng = Random(49);
        let mut large = 0;
        let mut centroid = Vec3::ZERO;
        for _ in 0..10000 {
            let (index, u, w) = birth(&model, &mut rng);
            let v = interpolate(model.faces[index].corners, u, w);
            assert!(v.p.x >= 0. && v.p.y >= 0.);
            assert!(v.n.abs_diff_eq(Vec3::Z, 1e-6));
            if v.p.z > 0.5 {
                assert!(v.p.x / 3. + v.p.y <= 1.00001);
                centroid += v.p;
                large += 1
            } else {
                assert!(v.p.x + v.p.y <= 1.00001)
            }
        }
        assert!((7300..7700).contains(&large));
        assert!((centroid / (large as f32)).abs_diff_eq(Vec3::new(1., 1. / 3., 1.), 0.035));
    }
}
