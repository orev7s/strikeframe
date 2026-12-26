//! Static GLB 2.0 subset. All binary ranges are checked before touching any
//! element. Buffer URIs are never opened. See docs/meshes.md for the profile.
use super::*;
use glam::{Mat3, Mat4, Quat};
use serde::Deserialize;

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
    animations: Option<serde::de::IgnoredAny>,
    skins: Option<serde::de::IgnoredAny>,
    images: Option<serde::de::IgnoredAny>,
    textures: Option<serde::de::IgnoredAny>,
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
    base_color_texture: Option<serde::de::IgnoredAny>,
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
    fn read(&self) -> Result<Material> {
        let p = &self.pbr_metallic_roughness;
        if self.alpha_mode.as_deref().unwrap_or("OPAQUE") != "OPAQUE" {
            return Err(
                "only OPAQUE GLB materials are supported. Use layer opacity to fade a mesh".into(),
            );
        }
        if self.normal_texture.is_some()
            || self.emissive_texture.is_some()
            || self.occlusion_texture.is_some()
            || p.base_color_texture.is_some()
            || p.metallic_roughness_texture.is_some()
        {
            return Err("texture maps unsupported. Export flat materials or vertex colors".into());
        }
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
            emission: Vec3::from_array(self.emissive_factor) * strength,
            metallic,
            roughness,
            two_sided: self.double_sided,
        })
    }
}

impl Node {
    fn transform(&self) -> Result<Mat4> {
        if self.skin.is_some() {
            return Err("skinned nodes unsupported".into());
        }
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
    fn vec3(&self, i: usize) -> Vec3 {
        let b = self.element(i);
        let read = |k: usize| {
            let bytes = &b[k * self.bytes..];
            match self.bytes {
                1 => f32::from(bytes[0]) / 255.,
                2 => f32::from(u16::from_le_bytes(bytes[..2].try_into().unwrap())) / 65535.,
                _ => f32::from_bits(word(bytes)),
            }
        };
        Vec3::new(read(0), read(1), read(2))
    }
}

struct Reader<'a> {
    doc: Document,
    bin: &'a [u8],
}
impl Reader<'_> {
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
            (5121, false, "indices", "SCALAR") | (5121, true, "COLOR_0", "VEC3" | "VEC4") => 1,
            (5123, false, "indices", "SCALAR") | (5123, true, "COLOR_0", "VEC3" | "VEC4") => 2,
            (5125, false, "indices", "SCALAR")
            | (5126, false, "COLOR_0", "VEC3" | "VEC4")
            | (5126, false, "POSITION" | "NORMAL", "VEC3") => 4,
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
            return Err("expected static TRIANGLES (mode 4), without morph targets".into());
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
        if normals.as_ref().is_some_and(|v| v.count != pos.count)
            || colors.as_ref().is_some_and(|v| v.count != pos.count)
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
        if d.animations.is_some() || d.skins.is_some() {
            return Err("animations and skins unsupported. Export a static mesh".into());
        }
        if d.textures.is_some() || d.images.is_some() {
            return Err(
                "GLB textures unsupported. Export material factors or vertex colors".into(),
            );
        }
        for ext in d.extensions_required.iter().chain(&d.extensions_used) {
            if ext != STRENGTH {
                return Err(format!("unsupported glTF extension {ext}"));
            }
        }
        if d.nodes.len() > MAX_PARTS || d.meshes.len() > MAX_PARTS || d.materials.len() > 1024 {
            return Err("GLB exceeds 4096 nodes/meshes or 1024 materials".into());
        }
        let mut model = Model::default();
        for surface in &d.materials {
            model.materials.push(surface.read()?);
        }
        model.materials.push(Surface::default().read()?);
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
            .map(|i| (i, Mat4::IDENTITY, 1))
            .collect::<Vec<_>>();
        let mut seen = vec![false; d.nodes.len()];
        while let Some((id, parent_transform, depth)) = stack.pop() {
            let node = d.nodes.get(id).ok_or("node index out of range")?;
            if seen[id] || (depth == 1 && parent[id]) || depth > 64 {
                return Err(format!(
                    "node {id}: repeated node, cycle or hierarchy deeper than 64"
                ));
            }
            seen[id] = true;
            let m = parent_transform * node.transform()?;
            let determinant = Mat3::from_mat4(m).determinant();
            if !m.is_finite() || !determinant.is_finite() || determinant.abs() < 1e-24 {
                return Err(format!("node {id}: invalid or singular transform"));
            }
            if let Some(index) = node.mesh {
                let mesh = d.meshes.get(index).ok_or("mesh index out of range")?;
                let first = model.faces.len();
                if mesh.primitives.is_empty() {
                    return Err(format!("mesh {index} has no primitives"));
                }
                for (k, p) in mesh.primitives.iter().enumerate() {
                    self.primitive(&mut model, m, p)
                        .map_err(|e| format!("node {id} mesh {index} primitive {k}: {e}"))?;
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
            stack.extend(node.children.iter().rev().map(|&i| (i, m, depth + 1)));
        }
        if no_scene && seen.contains(&false) {
            return Err("node hierarchy contains a cycle".into());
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
pub(super) fn parse(data: &[u8]) -> Result<Model> {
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
    Reader {
        doc,
        bin: &bin[..len],
    }
    .build()
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
