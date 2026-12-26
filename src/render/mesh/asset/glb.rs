//! GLB 2.0 subset. All binary ranges are checked before touching any
//! element. Buffer URIs are never opened. See docs/meshes.md for the profile.
use super::*;
use glam::{Mat3, Mat4, Quat};
use serde::Deserialize;

pub(super) mod animation;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    asset: Asset,
    buffers: Vec<Buffer>,
    buffer_views: Vec<View>,
    accessors: Vec<Accessor>,
    #[serde(default)]
    materials: Vec<Surface>,
    meshes: Vec<Mesh>,
    nodes: Vec<Node>,
    #[serde(default)]
    scenes: Vec<Scene>,
    scene: Option<usize>,
    #[serde(default)]
    extensions_used: Vec<String>,
    #[serde(default)]
    extensions_required: Vec<String>,
    #[serde(default)]
    animations: Vec<animation::Definition>,
    skins: Option<serde::de::IgnoredAny>,
    #[serde(default)]
    images: Vec<ImageDef>,
    #[serde(default)]
    textures: Vec<TextureDef>,
    #[serde(default)]
    samplers: Vec<texture::SamplerDef>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImageDef {
    uri: Option<String>,
    buffer_view: Option<usize>,
    mime_type: Option<String>,
}
#[derive(Deserialize)]
struct TextureDef {
    source: Option<usize>,
    sampler: Option<usize>,
    extensions: Option<serde::de::IgnoredAny>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BaseColorTexture {
    index: usize,
    #[serde(default)]
    tex_coord: usize,
    extensions: Option<serde::de::IgnoredAny>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Asset {
    version: String,
    min_version: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Buffer {
    byte_length: usize,
    uri: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct View {
    buffer: usize,
    #[serde(default)]
    byte_offset: usize,
    byte_length: usize,
    byte_stride: Option<usize>,
    target: Option<u32>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Accessor {
    buffer_view: Option<usize>,
    #[serde(default)]
    byte_offset: usize,
    #[serde(rename = "type")]
    kind: String,
    component_type: u32,
    #[serde(default)]
    normalized: bool,
    count: usize,
    sparse: Option<serde::de::IgnoredAny>,
    min: Option<Vec<f32>>,
    max: Option<Vec<f32>>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Surface {
    pbr_metallic_roughness: Pbr,
    double_sided: bool,
    alpha_mode: Option<String>,
    emissive_factor: [f32; 3],
    extensions: HashMap<String, Strength>,
    emissive_texture: Option<serde::de::IgnoredAny>,
    normal_texture: Option<serde::de::IgnoredAny>,
    occlusion_texture: Option<serde::de::IgnoredAny>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Strength {
    emissive_strength: Option<f32>,
}
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Pbr {
    base_color_factor: Option<[f32; 4]>,
    metallic_factor: Option<f32>,
    roughness_factor: Option<f32>,
    base_color_texture: Option<BaseColorTexture>,
    metallic_roughness_texture: Option<serde::de::IgnoredAny>,
}
#[derive(Deserialize)]
struct Mesh {
    name: Option<String>,
    primitives: Vec<Primitive>,
}
#[derive(Deserialize)]
struct Primitive {
    mode: Option<u32>,
    attributes: HashMap<String, usize>,
    indices: Option<usize>,
    material: Option<usize>,
    targets: Option<serde::de::IgnoredAny>,
}
#[derive(Deserialize)]
struct Node {
    name: Option<String>,
    mesh: Option<usize>,
    #[serde(default)]
    children: Vec<usize>,
    translation: Option<[f32; 3]>,
    rotation: Option<[f32; 4]>,
    scale: Option<[f32; 3]>,
    matrix: Option<[f32; 16]>,
    skin: Option<usize>,
}
#[derive(Deserialize)]
struct Scene {
    #[serde(default)]
    nodes: Vec<usize>,
}

const STRENGTH: &str = "KHR_materials_emissive_strength";
impl Surface {
    fn read(&self, textures: &[Texture]) -> Result<Material> {
        let p = &self.pbr_metallic_roughness;
        if self.alpha_mode.as_deref().unwrap_or("OPAQUE") != "OPAQUE" {
            return Err(
                "only OPAQUE GLB materials are supported. Use layer opacity to fade a mesh".into(),
            );
        }
        for (name, map) in [
            ("normalTexture", &self.normal_texture),
            ("emissiveTexture", &self.emissive_texture),
            ("occlusionTexture", &self.occlusion_texture),
            ("metallicRoughnessTexture", &p.metallic_roughness_texture),
        ] {
            if map.is_some() {
                return Err(format!(
                    "unsupported {name}. Export only an opaque PNG base color map"
                ));
            }
        }
        let texture = if let Some(slot) = &p.base_color_texture {
            if slot.tex_coord != 0 || slot.extensions.is_some() {
                return Err("use TEXCOORD_0 for base color and bake any texture transforms".into());
            }
            Some(
                *textures
                    .get(slot.index)
                    .ok_or_else(|| format!("no base color texture {}", slot.index))?,
            )
        } else {
            None
        };
        if let Some(name) = self.extensions.keys().find(|s| *s != STRENGTH) {
            return Err(format!("unsupported material extension {name}"));
        }
        let strength = self
            .extensions
            .get(STRENGTH)
            .and_then(|s| s.emissive_strength)
            .unwrap_or(1.);
        let [r, g, b, a] = p.base_color_factor.unwrap_or([1.; 4]);
        let metallic = p.metallic_factor.unwrap_or(1.);
        let roughness = p.roughness_factor.unwrap_or(1.);
        if ![r, g, b, a, metallic, roughness]
            .into_iter()
            .chain(self.emissive_factor)
            .all(|x| (0.0..=1.).contains(&x))
            || !(0.0..=64.).contains(&strength)
        {
            return Err("invalid material factor (0..1) or emissive strength (0..64)".into());
        }
        Ok(Material {
            base: Vec3::new(r, g, b),
            texture,
            emission: Vec3::from_array(self.emissive_factor) * strength,
            metallic,
            roughness,
            two_sided: self.double_sided,
        })
    }
}

impl Node {
    fn transform(&self) -> Result<Mat4> {
        if let Some(m) = self.matrix {
            if self.rotation.is_some()
                || self.translation.is_some()
                || self.scale.is_some()
                || [m[3], m[7], m[11], m[15]] != [0., 0., 0., 1.]
            {
                return Err("expected affine node matrix without TRS".into());
            }
            return Ok(Mat4::from_cols_array(&m));
        }
        let q = Quat::from_array(self.rotation.unwrap_or([0., 0., 0., 1.]));
        if (q.length_squared() - 1.).abs() > 0.002 {
            return Err("invalid rotation quaternion".into());
        }
        Ok(Mat4::from_scale_rotation_translation(
            Vec3::from(self.scale.unwrap_or([1.; 3])),
            q.normalize(),
            Vec3::from(self.translation.unwrap_or([0.; 3])),
        ))
    }
}

struct Stream<'a> {
    data: &'a [u8],
    count: usize,
    stride: usize,
    bytes: usize,
}

impl Stream<'_> {
    fn element(&self, i: usize) -> &[u8] {
        &self.data[i * self.stride..]
    }
    fn index(&self, i: usize) -> usize {
        let bytes = self.element(i);
        match self.bytes {
            1 => usize::from(bytes[0]),
            2 => usize::from(u16::from_le_bytes(bytes[..2].try_into().unwrap())),
            _ => word(bytes) as usize,
        }
    }
    fn components<const N: usize>(&self, i: usize) -> [f32; N] {
        let b = self.element(i);
        std::array::from_fn(|k| {
            let bytes = &b[k * self.bytes..];
            match self.bytes {
                1 => f32::from(bytes[0]) / 255.,
                2 => f32::from(u16::from_le_bytes(bytes[..2].try_into().unwrap())) / 65535.,
                _ => f32::from_bits(word(bytes)),
            }
        })
    }
    fn vec3(&self, i: usize) -> Vec3 {
        Vec3::from_array(self.components(i))
    }
}

struct Reader<'a> {
    doc: Document,
    bin: &'a [u8],
    texture_limit: usize,
}
impl Reader<'_> {
    fn image_view(&self, i: usize, image: &ImageDef) -> Result<&View> {
        if image.uri.is_some() || image.mime_type.as_deref() != Some("image/png") {
            return Err(format!(
                "image {i}: embed a PNG in a GLB bufferView, without a URI"
            ));
        }
        let view = image
            .buffer_view
            .and_then(|id| self.doc.buffer_views.get(id))
            .ok_or_else(|| format!("image {i}: missing GLB bufferView"))?;
        if view.buffer != 0
            || view.byte_stride.is_some()
            || view.target.is_some()
            || view.byte_offset > self.bin.len()
            || view.byte_length > self.bin.len() - view.byte_offset
        {
            return Err(format!(
                "image {i}: invalid PNG bufferView range, stride or target"
            ));
        }
        Ok(view)
    }

    fn textures(&self, model: &mut Model) -> Result<Vec<Texture>> {
        let d = &self.doc;
        if d.images.len() > 128 || d.samplers.len() > 1024 || d.textures.len() > 1024 {
            return Err("GLB exceeds 128 images or 1024 textures/samplers".into());
        }
        let samplers = d
            .samplers
            .iter()
            .enumerate()
            .map(|(i, s)| s.read().map_err(|e| format!("sampler {i}: {e}")))
            .collect::<Result<Vec<_>>>()?;
        let mut remaining = texture::MAX_PIXELS;
        let mut bytes_left = self.texture_limit;
        let mut compressed = 0;
        let mut ranges = HashMap::new();
        let mut sources = Vec::new();
        for (i, image) in d.images.iter().enumerate() {
            let view = self.image_view(i, image)?;
            let key = (view.byte_offset, view.byte_length);
            // Repeated materials and even repeated image definitions can share one view.
            if let Some(&index) = ranges.get(&key) {
                sources.push(index);
                continue;
            }
            compressed += view.byte_length;
            if compressed > MAX_BYTES as usize {
                return Err("GLB image views exceed 32 MiB".into());
            }
            let data = &self.bin[view.byte_offset..][..view.byte_length];
            let decoded = Image::decode(data, &mut remaining, bytes_left)
                .map_err(|e| format!("image {i} PNG: {e}"))?;
            bytes_left -= decoded.bytes();
            sources.push(model.images.len());
            ranges.insert(key, model.images.len());
            model.images.push(decoded);
        }
        d.textures
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if t.extensions.is_some() {
                    return Err(format!("texture {i}: remove extensions and embed a PNG"));
                }
                let image = *t
                    .source
                    .and_then(|j| sources.get(j))
                    .ok_or_else(|| format!("texture {i}: missing source image"))?;
                let sampler = match t.sampler {
                    Some(j) => *samplers
                        .get(j)
                        .ok_or_else(|| format!("texture {i}: no sampler {j}"))?,
                    None => texture::Sampler::default(),
                };
                Ok(Texture { image, sampler })
            })
            .collect()
    }

    fn stream(&self, id: usize, semantic: &str) -> Result<Stream<'_>> {
        let a = self
            .doc
            .accessors
            .get(id)
            .ok_or_else(|| format!("no accessor {id} for {semantic}"))?;
        if a.sparse.is_some() {
            return Err(format!("sparse {semantic} accessor unsupported"));
        }
        let indices = semantic == "indices";
        let bytes = match (a.component_type, a.normalized, semantic, a.kind.as_str()) {
            (5121, false, "indices", "SCALAR")
            | (5121, true, "COLOR_0", "VEC3" | "VEC4")
            | (5121, true, "TEXCOORD_0", "VEC2") => 1,
            (5123, false, "indices", "SCALAR")
            | (5123, true, "COLOR_0", "VEC3" | "VEC4")
            | (5123, true, "TEXCOORD_0", "VEC2") => 2,
            (5125, false, "indices", "SCALAR")
            | (5126, false, "COLOR_0", "VEC3" | "VEC4")
            | (5126, false, "TEXCOORD_0", "VEC2")
            | (5126, false, "animation time", "SCALAR")
            | (5126, false, "rotation", "VEC4")
            | (5126, false, "POSITION" | "NORMAL" | "translation" | "scale", "VEC3") => 4,
            _ => {
                return Err(format!(
                    "unsupported {semantic} accessor {id} type {} {}",
                    a.kind, a.component_type
                ));
            }
        };
        let size = bytes
            * match a.kind.as_str() {
                "SCALAR" => 1,
                "VEC2" => 2,
                "VEC3" => 3,
                _ => 4,
            };
        let v = a
            .buffer_view
            .and_then(|v| self.doc.buffer_views.get(v))
            .ok_or_else(|| format!("missing view for {semantic} accessor {id}"))?;
        let stride = v.byte_stride.unwrap_or(size);
        let valid_range = v.byte_offset <= self.bin.len()
            && v.byte_length <= self.bin.len() - v.byte_offset
            && a.byte_offset < v.byte_length;
        if v.buffer != 0
            || !valid_range
            || a.byte_offset % bytes != 0
            || v.byte_offset % bytes != 0
            || (matches!(
                semantic,
                "animation time" | "translation" | "rotation" | "scale"
            ) && (v.byte_stride.is_some() || v.target.is_some()))
            || (indices && v.byte_stride.is_some())
            || (!indices && (stride % 4 != 0 || a.byte_offset % 4 != 0))
            || !(size..=252).contains(&stride)
            || !(1..=MAX_VERTICES).contains(&a.count)
            || (a.count - 1) * stride + size > v.byte_length - a.byte_offset
        {
            return Err(format!(
                "invalid {semantic} accessor {id} range, alignment, stride or count"
            ));
        }
        Ok(Stream {
            data: &self.bin[v.byte_offset + a.byte_offset..v.byte_offset + v.byte_length],
            count: a.count,
            stride,
            bytes,
        })
    }

    fn primitive(&self, model: &mut Model, m: Mat4, p: &Primitive) -> Result<()> {
        if p.mode.unwrap_or(4) != 4 || p.targets.is_some() {
            return Err(
                "expected TRIANGLES (mode 4). Bake shape keys into fixed geometry before export"
                    .into(),
            );
        }
        let material = match p.material {
            Some(i) if i >= self.doc.materials.len() => return Err(format!("no material {i}")),
            Some(i) => i,
            None => self.doc.materials.len(),
        };
        let attr = |name: &str| {
            p.attributes
                .get(name)
                .map(|&id| self.stream(id, name))
                .transpose()
        };
        let pos = attr("POSITION")?.ok_or("missing POSITION attribute")?;
        let normals = attr("NORMAL")?;
        let colors = attr("COLOR_0")?;
        let uv = if model.materials[material].texture.is_some() {
            Some(
                attr("TEXCOORD_0")?
                    .ok_or("missing TEXCOORD_0. Export UVs for the base color map")?,
            )
        } else {
            None
        };
        if normals.as_ref().is_some_and(|v| v.count != pos.count)
            || colors.as_ref().is_some_and(|v| v.count != pos.count)
            || uv.as_ref().is_some_and(|v| v.count != pos.count)
        {
            return Err("vertex attribute counts differ".into());
        }
        let indices = p.indices.map(|id| self.stream(id, "indices")).transpose()?;
        let count = indices.as_ref().map_or(pos.count, |s| s.count);
        if !count.is_multiple_of(3) {
            return Err("triangle index/vertex count must be a multiple of 3".into());
        }
        model.vertices += pos.count;
        if model.vertices > MAX_VERTICES {
            return Err(format!("over {MAX_VERTICES} vertices after instancing"));
        }
        let linear = Mat3::from_mat4(m);
        let normal = linear.inverse().transpose();
        let mirror = linear.determinant() < 0.;
        let vertices = (0..pos.count)
            .map(|i| {
                let n = if let Some(v) = &normals {
                    (normal * v.vec3(i))
                        .try_normalize()
                        .ok_or("invalid GLB normal")?
                } else {
                    Vec3::ZERO
                };
                Vertex {
                    p: m.transform_point3(pos.vec3(i)),
                    n,
                    rgb: colors.as_ref().map_or(Vec3::ONE, |v| v.vec3(i)),
                    uv: uv
                        .as_ref()
                        .map_or(Vec2::ZERO, |v| Vec2::from_array(v.components(i))),
                }
                .validate()
            })
            .collect::<Result<Vec<_>>>()?;
        for start in (0..count).step_by(3) {
            let mut corners = [Vertex::default(); 3];
            for (k, v) in corners.iter_mut().enumerate() {
                let i = indices
                    .as_ref()
                    .map_or(start + k, |idx| idx.index(start + k));
                *v = *vertices
                    .get(i)
                    .ok_or_else(|| format!("index {i} out of range for {} positions", pos.count))?;
            }
            if mirror {
                corners.swap(1, 2)
            }
            model.triangle(corners, material)?;
        }
        Ok(())
    }

    fn build(&self) -> Result<Model> {
        let d = &self.doc;
        if d.asset.version != "2.0" || d.asset.min_version.as_deref().is_some_and(|v| v != "2.0") {
            return Err("expected glTF 2.0".into());
        }
        if d.skins.is_some() || d.nodes.iter().any(|n| n.skin.is_some()) {
            return Err(
                "skins unsupported. Export rigid object transforms without armatures".into(),
            );
        }
        for ext in d.extensions_required.iter().chain(&d.extensions_used) {
            if ext != STRENGTH {
                if ext == "KHR_texture_transform" {
                    return Err(
                        "unsupported KHR_texture_transform. Bake transforms into TEXCOORD_0".into(),
                    );
                }
                return Err(format!(
                    "unsupported glTF extension {ext}. Export an uncompressed GLB with ordinary object keys"
                ));
            }
        }
        if d.nodes.len() > MAX_PARTS || d.meshes.len() > MAX_PARTS || d.materials.len() > 1024 {
            return Err("GLB exceeds 4096 nodes/meshes or 1024 materials".into());
        }
        let mut model = Model::default();
        let animated = !d.animations.is_empty();
        if animated {
            model.motion = self.motion()?;
        }
        let textures = self.textures(&mut model)?;
        for (i, surface) in d.materials.iter().enumerate() {
            model.materials.push(
                surface
                    .read(&textures)
                    .map_err(|e| format!("material {i}: {e}"))?,
            );
        }
        model.materials.push(Surface::default().read(&textures)?);
        let mut parent = vec![false; d.nodes.len()];
        for n in &d.nodes {
            for &id in &n.children {
                let slot = parent.get_mut(id).ok_or("child node out of range")?;
                if *slot {
                    return Err(format!("repeated parent for node {id}"));
                }
                *slot = true;
            }
        }
        let no_scene = d.scenes.is_empty() && d.scene.is_none();
        let roots = if no_scene {
            parent
                .iter()
                .enumerate()
                .filter_map(|(id, &p)| (!p).then_some(id))
                .collect()
        } else {
            d.scenes
                .get(d.scene.unwrap_or(0))
                .ok_or("invalid scene index")?
                .nodes
                .clone()
        };
        let mut stack = roots
            .into_iter()
            .rev()
            .map(|i| (i, Mat4::IDENTITY, None, 1))
            .collect::<Vec<_>>();
        let mut seen = vec![false; d.nodes.len()];
        while let Some((id, parent_transform, parent_index, depth)) = stack.pop() {
            let node = d.nodes.get(id).ok_or("node index out of range")?;
            if seen[id] || (depth == 1 && parent[id]) || depth > 64 {
                return Err(format!(
                    "node {id}: repeated node, cycle or hierarchy deeper than 64"
                ));
            }
            seen[id] = true;
            let local = node.transform()?;
            let m = parent_transform * local;
            let determinant = Mat3::from_mat4(m).determinant();
            if !m.is_finite() || !determinant.is_finite() || determinant.abs() < 1e-24 {
                return Err(format!("node {id}: invalid or singular transform"));
            }
            let node_index = animated.then(|| model.motion.push(id, parent_index, node, local));
            if let Some(index) = node.mesh {
                let mesh = d.meshes.get(index).ok_or("mesh index out of range")?;
                let first = model.faces.len();
                if mesh.primitives.is_empty() {
                    return Err(format!("mesh {index} has no primitives"));
                }
                for (k, p) in mesh.primitives.iter().enumerate() {
                    self.primitive(&mut model, if animated { Mat4::IDENTITY } else { m }, p)
                        .map_err(|e| format!("node {id} mesh {index} primitive {k}: {e}"))?;
                }
                if let Some(index) = node_index {
                    model.motion.bind(model.faces.len(), index);
                }
                let fallback = format!("node {id}");
                model.part(
                    node.name
                        .as_ref()
                        .or(mesh.name.as_ref())
                        .unwrap_or(&fallback),
                    first,
                )?;
            }
            stack.extend(
                node.children
                    .iter()
                    .rev()
                    .map(|&i| (i, m, node_index, depth + 1)),
            );
        }
        if no_scene && seen.contains(&false) {
            return Err("node hierarchy contains a cycle".into());
        }
        if animated {
            model.motion.fit(&mut model.faces)?;
        }
        Ok(model)
    }
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}
fn chunk<'a>(data: &mut &'a [u8], tag: &[u8; 4]) -> Result<&'a [u8]> {
    if data.get(4..8) != Some(tag) {
        return Err(format!(
            "missing GLB {} chunk",
            String::from_utf8_lossy(tag)
        ));
    }
    let n = word(data) as usize;
    if !n.is_multiple_of(4) || n > data.len() - 8 {
        return Err("invalid GLB chunk length".into());
    }
    let (payload, rest) = data[8..].split_at(n);
    *data = rest;
    Ok(payload)
}
fn reader(data: &[u8], texture_limit: usize) -> Result<Reader<'_>> {
    if data.len() < 12
        || &data[..4] != b"glTF"
        || word(&data[4..]) != 2
        || word(&data[8..]) as usize != data.len()
    {
        return Err("invalid GLB 2.0 header or length".into());
    }
    let mut chunks = &data[12..];
    let json = chunk(&mut chunks, b"JSON")?;
    if json.len() > 4 << 20 {
        return Err("GLB JSON exceeds 4 MiB".into());
    }
    let doc: Document = serde_json::from_slice(json).map_err(|e| format!("GLB JSON: {e}"))?;
    if doc.buffers.len() != 1 || doc.buffers[0].uri.is_some() {
        return Err("expected one embedded BIN buffer, no external URIs".into());
    }
    let bin = chunk(&mut chunks, b"BIN\0")?;
    let len = doc.buffers[0].byte_length;
    if !chunks.is_empty() || len > bin.len() || bin.len() - len > 3 {
        return Err("unexpected GLB chunk or BIN length mismatch".into());
    }
    Ok(Reader {
        doc,
        bin: &bin[..len],
        texture_limit,
    })
}

pub(super) fn parse(data: &[u8], texture_limit: usize) -> Result<Model> {
    reader(data, texture_limit)?.build()
}

/// Admission hint for a small embedded GLB. The normal loader still validates
/// the selected scene, animation, vertex data and complete PNG streams.
pub struct GlbFootprint {
    pub triangles: u64,
    pub bytes: u64,
}

impl GlbFootprint {
    pub fn estimate(data: &[u8]) -> Option<Self> {
        if data.len() > 1 << 20 || word(data.get(12..16)?) > 64 << 10 {
            return None;
        }
        let r = reader(data, texture::MAX_RESIDENT).ok()?;
        let d = &r.doc;
        if d.asset.version != "2.0"
            || !d.extensions_used.is_empty()
            || !d.extensions_required.is_empty()
            || d.skins.is_some()
            || d.nodes.len() > 256
            || d.images.len() > 16
        {
            return None;
        }
        // Include every node instance, even in unselected scenes, and every
        // triangle including degenerates. Never walk an unvalidated hierarchy.
        let (mut faces, mut vertices) = (0, 0);
        for id in d.nodes.iter().filter_map(|n| n.mesh) {
            for p in &d.meshes.get(id)?.primitives {
                let positions = r
                    .stream(*p.attributes.get("POSITION")?, "POSITION")
                    .ok()?
                    .count;
                let count = match p.indices {
                    Some(id) => r.stream(id, "indices").ok()?.count,
                    None => positions,
                };
                if p.mode.unwrap_or(4) != 4 || p.targets.is_some() || !count.is_multiple_of(3) {
                    return None;
                }
                faces += count / 3;
                vertices += positions;
                if faces > MAX_FACES || vertices > MAX_VERTICES {
                    return None;
                }
            }
        }
        let mut pixels = 0;
        for (i, image) in d.images.iter().enumerate() {
            let v = r.image_view(i, image).ok()?;
            let png = &r.bin[v.byte_offset..][..v.byte_length];
            let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
            let (w, h) = decoder.read_header_info().ok()?.size();
            if w > 4096 || h > 4096 {
                return None;
            }
            pixels += (w * h) as usize;
            if pixels > texture::MAX_PIXELS {
                return None;
            }
        }
        // Recently written sources may be read again while cached. Include
        // vertex scratch, growing face storage, RGBA8 and parser/clip scratch.
        let bytes = 2 * data.len()
            + 2 * vertices * size_of::<Vertex>()
            + faces.next_power_of_two() * size_of::<Face>()
            + 4 * pixels
            + (8 << 20);
        (faces > 0).then_some(Self {
            triangles: faces as u64,
            bytes: bytes as u64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(data: &[u8]) -> Result<Model> {
        super::parse(data, texture::MAX_RESIDENT)
    }

    fn encoded(doc: &Value, bin: &[u8]) -> Vec<u8> {
        let mut bytes = b"glTF".to_vec();
        let mut json = serde_json::to_vec(doc).unwrap();
        json.resize(json.len().next_multiple_of(4), b' ');
        for x in [2, 28 + json.len() + bin.len(), json.len()] {
            bytes.extend_from_slice(&(x as u32).to_le_bytes());
        }
        bytes.extend_from_slice(b"JSON");
        bytes.extend_from_slice(&json);
        bytes.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        bytes.extend_from_slice(b"BIN\0");
        bytes.extend_from_slice(bin);
        bytes
    }

    fn fixture() -> (Value, Vec<u8>) {
        let mut bin = Vec::new();
        // Interleaved vertex color, position and normal. Index is a byte.
        for p in [[0_f32, 0., 0.], [1., 0., 0.], [0., 1., 0.]] {
            bin.extend_from_slice(&[255, 128, 0, 255]);
            for x in p.into_iter().chain([0., 0., 1.]) {
                bin.extend_from_slice(&x.to_le_bytes())
            }
        }
        bin.extend_from_slice(&[0, 1, 2, 0]);
        let doc = json!({
            "asset":{"version":"2.0"},"scenes":[{"nodes":[0]}],
            "nodes":[{"translation":[2,3,4],"children":[1,2]},
                {"mesh":0,"name":"Mirror","scale":[-2,1,1]},
                {"mesh":1,"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,4,0,0,1]}],
            "meshes":[
                {"primitives":[{"attributes":{"POSITION":0,"NORMAL":1,"COLOR_0":2},"indices":3,"material":0}]},
                {"primitives":[{"attributes":{"POSITION":0}}]}],
            "materials":[{"pbrMetallicRoughness":{"baseColorFactor":[0.2,0.4,0.8,1.0]},
                "emissiveFactor":[0,0.5,0],"extensions":{"KHR_materials_emissive_strength":{"emissiveStrength":3}}}],
            "accessors":[
                {"bufferView":0,"byteOffset":4,"componentType":5126,"type":"VEC3","count":3},
                {"bufferView":0,"byteOffset":16,"componentType":5126,"type":"VEC3","count":3},
                {"bufferView":0,"componentType":5121,"normalized":true,"type":"VEC4","count":3},
                {"bufferView":1,"componentType":5121,"type":"SCALAR","count":3}],
            "bufferViews":[{"buffer":0,"byteStride":28,"byteLength":84},{"buffer":0,"byteOffset":84,"byteLength":3}],
            "buffers":[{"byteLength":87}]
        });
        (doc, bin)
    }

    #[test]
    fn transformed_instances_with_and_without_indices() {
        let (doc, bin) = fixture();
        let model = parse(&encoded(&doc, &bin)).unwrap();
        assert_eq!(
            model.bounds(),
            (Vec3::new(0., 3., 4.), Vec3::new(7., 4., 4.))
        );
        assert_eq!(model.faces.len(), 2);
        assert_eq!(model.parts[0], ("Mirror".into(), 1));
        let [a, b, c] = model.faces[0].corners;
        assert_eq!(a.rgb, Vec3::new(1., 128. / 255., 0.));
        assert_eq!(a.n, Vec3::Z);
        assert!((b.p - a.p).cross(c.p - a.p).dot(a.n) > 0.);
        assert_eq!(model.materials[0].base, Vec3::new(0.2, 0.4, 0.8));
        assert_eq!(model.materials[0].emission, Vec3::Y * 1.5);
        assert_eq!(model.faces[1].corners[0].n, Vec3::Z);
    }

    #[test]
    fn corrupt_or_unsupported_assets_are_errors() {
        let (doc, bin) = fixture();
        let bytes = encoded(&doc, &bin);
        for n in 0..bytes.len() {
            assert!(parse(&bytes[..n]).is_err());
        }
        let mut broken = bin.clone();
        broken[4..8].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(
            parse(&encoded(&doc, &broken))
                .err()
                .unwrap()
                .contains("finite")
        );
        let mut broken = bin.clone();
        broken[86] = 17;
        assert!(
            parse(&encoded(&doc, &broken))
                .err()
                .unwrap()
                .contains("index 17")
        );
        for (path, value) in [
            ("/buffers/0", json!({"uri":"missing.bin","byteLength":87})),
            ("/bufferViews/0/byteStride", json!(7)),
            ("/bufferViews/0/byteLength", json!(82)),
            ("/accessors/0/count", json!(usize::MAX)),
            ("/accessors/0/byteOffset", json!(usize::MAX)),
            ("/nodes/0/children/0", json!(0)),
            ("/nodes/1/scale", json!([1, 0, 1])),
            ("/materials/0", json!({"alphaMode":"BLEND"})),
            ("/meshes/0/primitives/0/indices", json!(7)),
            ("/asset/version", json!("1.0")),
        ] {
            let mut d = doc.clone();
            *d.pointer_mut(path).unwrap() = value;
            assert!(parse(&encoded(&d, &bin)).is_err(), "{path}");
        }
        for (key, value) in [
            ("skins", json!([{}])),
            ("animations", json!([{}])),
            ("images", json!([{}])),
            ("extensionsRequired", json!(["KHR_draco_mesh_compression"])),
        ] {
            let mut d = doc.clone();
            d[key] = value;
            assert!(parse(&encoded(&d, &bin)).is_err(), "{key}");
        }
    }

    fn painted() -> (Value, Vec<u8>) {
        let (mut doc, mut bin) = fixture();
        // VEC2 UBYTE with four-byte vertex alignment.
        bin.extend([0, 0, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0]);
        let start = bin.len();
        let mut encoder = png::Encoder::new(&mut bin, 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[255, 0, 0])
            .unwrap();
        let bytes = bin.len() - start;
        doc["buffers"][0]["byteLength"] = json!(bin.len());
        bin.resize(bin.len().next_multiple_of(4), 0);
        let views = doc["bufferViews"].as_array_mut().unwrap();
        views.push(json!({"buffer":0,"byteOffset":88,"byteLength":12,"byteStride":4}));
        views.push(json!({"buffer":0,"byteOffset":start,"byteLength":bytes}));
        doc["accessors"].as_array_mut().unwrap().push(json!({
            "bufferView":2,"componentType":5121,"normalized":true,"type":"VEC2","count":3
        }));
        doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"] = json!(4);
        doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index":0});
        doc["images"] = json!([{"bufferView":3,"mimeType":"image/png"}]);
        doc["textures"] = json!([{"source":0,"sampler":0}]);
        doc["samplers"] = json!([{"wrapS":33648,"wrapT":33071,"minFilter":9987}]);
        (doc, bin)
    }

    #[test]
    fn normalized_uvs_follow_mirrored_winding_and_share_image_storage() {
        let (mut doc, mut bin) = painted();
        let alias = doc["images"][0].clone();
        doc["images"].as_array_mut().unwrap().push(alias);
        doc["textures"]
            .as_array_mut()
            .unwrap()
            .push(json!({"source":1}));
        doc["materials"]
            .as_array_mut()
            .unwrap()
            .push(json!({"pbrMetallicRoughness":{"baseColorTexture":{"index":1}}}));
        let mut second = doc["meshes"][0].clone();
        second["primitives"][0]["material"] = json!(1);
        doc["meshes"][1] = second;
        for kind in [5121, 5123] {
            doc["accessors"][4]["componentType"] = json!(kind);
            if kind == 5123 {
                bin[92..100].copy_from_slice(&[255, 255, 0, 0, 0, 0, 255, 255]);
            }
            let m = parse(&encoded(&doc, &bin)).unwrap();
            assert_eq!(
                m.faces[0].corners.map(|v| v.uv),
                [Vec2::ZERO, Vec2::Y, Vec2::X]
            );
            assert_eq!(
                m.faces[1].corners.map(|v| v.uv),
                [Vec2::ZERO, Vec2::X, Vec2::Y]
            );
            assert_eq!(m.texture_bytes(), 3);
            assert_eq!(
                m.materials[0].texture.unwrap().image,
                m.materials[1].texture.unwrap().image
            );
        }
    }

    #[test]
    fn invalid_texture_slots_views_and_images_are_errors() {
        let (doc, bin) = painted();
        for (path, value, detail) in [
            (
                "/images/0",
                json!({"uri":"bad.png","mimeType":"image/png"}),
                "embed",
            ),
            ("/images/0/mimeType", json!("image/jpeg"), "embed"),
            ("/images/0/bufferView", json!(90), "bufferView"),
            ("/bufferViews/3/byteLength", json!(usize::MAX), "range"),
            ("/bufferViews/3/byteOffset", json!(usize::MAX), "range"),
            ("/bufferViews/3/byteLength", json!(42), "PNG"),
            ("/textures/0/source", json!(3), "source"),
            ("/textures/0/sampler", json!(7), "sampler"),
            ("/samplers/0/wrapS", json!(7), "wrap"),
            ("/samplers/0/minFilter", json!(7), "minFilter"),
            (
                "/materials/0/pbrMetallicRoughness/baseColorTexture",
                json!({"index":3}),
                "texture 3",
            ),
            (
                "/materials/0/pbrMetallicRoughness/baseColorTexture",
                json!({"index":0,"texCoord":1}),
                "TEXCOORD_0",
            ),
            (
                "/meshes/0/primitives/0/attributes",
                json!({"POSITION":0}),
                "TEXCOORD_0",
            ),
            ("/accessors/4/count", json!(2), "counts"),
            ("/accessors/4/normalized", json!(false), "TEXCOORD_0"),
        ] {
            let mut d = doc.clone();
            *d.pointer_mut(path).unwrap() = value;
            let err = parse(&encoded(&d, &bin)).err().unwrap();
            assert!(err.contains(detail), "{path}: {err}");
        }
        for key in [
            "emissiveTexture",
            "normalTexture",
            "occlusionTexture",
            "metallicRoughnessTexture",
        ] {
            let mut d = doc.clone();
            let mat = &mut d["materials"][0];
            let target = if key == "metallicRoughnessTexture" {
                &mut mat["pbrMetallicRoughness"]
            } else {
                mat
            };
            target[key] = json!({"index":0});
            assert!(parse(&encoded(&d, &bin)).err().unwrap().contains(key));
        }
        assert!(
            super::parse(&encoded(&doc, &bin), 2)
                .err()
                .unwrap()
                .contains("128 MiB")
        );
        let mut bad = bin.clone();
        bad[100] = 0;
        assert!(
            parse(&encoded(&doc, &bad))
                .err()
                .unwrap()
                .contains("signature")
        );
    }

    fn animated() -> (Value, Vec<u8>) {
        let (mut doc, mut bin) = painted();
        // The two clips share their time and value streams. The second clip
        // targets the reflected child instead of the parent.
        for (data, kind) in [
            (&[0.25f32, 0.75][..], "SCALAR"),
            (&[1., 2., 3., 5., 4., 3.][..], "VEC3"),
        ] {
            let views = doc["bufferViews"].as_array_mut().unwrap();
            let id = views.len();
            views.push(json!({"buffer":0,"byteLength":data.len()*4,"byteOffset":bin.len()}));
            bin.extend(data.iter().flat_map(|v| v.to_le_bytes()));
            doc["accessors"]
                .as_array_mut()
                .unwrap()
                .push(json!({"type":kind,"bufferView":id,"count":2,"componentType":5126}));
        }
        doc["buffers"][0]["byteLength"] = json!(bin.len());
        doc["accessors"][5]["min"] = json!([0.25]);
        doc["accessors"][5]["max"] = json!([0.75]);
        doc["animations"] = json!([
            {"name":"Slide","channels":[{"sampler":0,"target":{"node":0,"path":"translation"}}],"samplers":[{"input":5,"output":6}]},
            {"name":"Step","channels":[{"sampler":0,"target":{"node":1,"path":"scale"}}],"samplers":[{"input":5,"output":6,"interpolation":"STEP"}]}
        ]);
        (doc, bin)
    }

    #[test]
    fn parent_tracks_and_step_keys_keep_rest_fit_and_textures() {
        let (doc, bin) = animated();
        let m = parse(&encoded(&doc, &bin)).unwrap();
        let corners = |clip, t, i: usize| {
            m.motion
                .frame(clip, t, 0.)
                .unwrap()
                .corners(i, m.faces[i].corners)
                .unwrap()
        };
        assert_eq!(m.bounds(), (Vec3::new(0., 3., 4.), Vec3::new(7., 4., 4.)));
        assert_eq!(m.motion.info()[1]["name"], "Step");
        assert_eq!(m.motion.info()[0]["duration_s"], 0.75);
        assert_eq!(corners(Some(0), 0., 0)[0].p, Vec3::new(1., 2., 3.));
        assert_eq!(corners(Some(0), 0.5, 1)[0].p, Vec3::new(7., 3., 3.));
        assert_eq!(corners(Some(0), 2., 0)[0].p, Vec3::new(5., 4., 3.));
        assert_eq!(corners(Some(1), 0.74999, 0)[1].p, Vec3::new(3., 3., 4.));
        assert_eq!(corners(Some(1), 0.75, 0)[1].p, Vec3::new(7., 3., 4.));
        assert_eq!(
            corners(None, 0., 0).map(|v| v.uv),
            [Vec2::ZERO, Vec2::Y, Vec2::X]
        );
        assert_eq!(
            corners(Some(1), 0., 0).map(|v| v.uv),
            [Vec2::ZERO, Vec2::X, Vec2::Y]
        );
        for i in 0..2 {
            let moving = m.motion.birth(Some(0), 0.4, i, m.faces[i].corners).unwrap();
            assert_eq!(moving.map(|v| v.p), corners(Some(0), 0.4, i).map(|v| v.p));
        }
    }

    #[test]
    fn animation_validation_rejects_bad_targets_data_and_singular_samples() {
        let (doc, bin) = animated();
        for (ptr, value, why) in [
            ("/animations/0/channels/0/target/node", json!(2), "matrix"),
            (
                "/animations/0/channels/0/target/node",
                json!(99),
                "out of range",
            ),
            (
                "/animations/0/channels/0/target/path",
                json!("weights"),
                "shape keys",
            ),
            ("/animations/0/channels/0/sampler", json!(42), "sampler"),
            (
                "/animations/1/samplers/0/interpolation",
                json!("CUBICSPLINE"),
                "counts",
            ),
            (
                "/animations/1/samplers/0/interpolation",
                json!("SMOOTH"),
                "LINEAR",
            ),
            ("/animations/0/samplers/0/output", json!(5), "translation"),
            ("/animations/0/samplers/0/input", json!(100), "accessor"),
            ("/accessors/5/min", json!([0]), "min"),
            ("/accessors/6/count", json!(1), "counts"),
        ] {
            let mut invalid = doc.clone();
            *invalid.pointer_mut(ptr).unwrap() = value;
            let err = parse(&encoded(&invalid, &bin)).err().unwrap();
            assert!(err.contains(why), "{ptr}: {err}");
        }
        let mut invalid = doc.clone();
        let channels = invalid["animations"][0]["channels"].as_array_mut().unwrap();
        channels.push(channels[0].clone());
        assert!(
            parse(&encoded(&invalid, &bin))
                .err()
                .unwrap()
                .contains("duplicate")
        );
        let start = bin.len() - 32;
        for (i, v) in [
            (0, -1f32),
            (4, 0.25),
            (4, 0.125),
            (0, f32::NAN),
            (8, 0.),
            (12, f32::INFINITY),
        ] {
            let mut bad = bin.clone();
            bad[start + i..start + i + 4].copy_from_slice(&v.to_le_bytes());
            assert!(parse(&encoded(&doc, &bad)).is_err());
        }
        let mut bad = doc;
        bad["animations"][1]["samplers"][0]["interpolation"] = json!("LINEAR");
        let mut flip = bin;
        flip[start + 8..start + 12].copy_from_slice(&(-5f32).to_le_bytes());
        let m = parse(&encoded(&bad, &flip)).unwrap();
        assert!(
            m.motion
                .frame(Some(1), 0.5, 0.)
                .err()
                .unwrap()
                .contains("singular")
        );
    }
}
