//! glTF 2.0 object animation. Cache local geometry and immutable channels,
//! then evaluate a parent-first matrix palette at the requested shutter time.
use super::*;
use glam::Vec4;

#[derive(Deserialize)]
pub(super) struct Definition {
    name: Option<String>,
    channels: Vec<Channel>,
    samplers: Vec<Sampler>,
}
#[derive(Deserialize)]
struct Channel {
    sampler: usize,
    target: Target,
}
#[derive(Deserialize)]
struct Target {
    node: Option<usize>,
    path: String,
}
#[derive(Deserialize)]
struct Sampler {
    input: usize,
    output: usize,
    interpolation: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Step,
    Linear,
    Cubic,
}

struct Track {
    times: Vec<f32>,
    samples: Vec<Vec4>,
    mode: Mode,
}

impl Track {
    fn at(&self, t: f32, rotation: bool, tolerance: f32) -> Vec4 {
        let next = self.times.partition_point(|&key| key <= t);
        // A mark minus an offset can cancel to one ULP before a key.
        // Snap to that key only within the scene operands' rounding error.
        let i = if next < self.times.len()
            && self.times[next] - t <= tolerance
            && (next == 0 || self.times[next] - t < t - self.times[next - 1])
        {
            next
        } else {
            next.saturating_sub(1)
        };
        let a = if self.mode == Mode::Cubic {
            3 * i + 1
        } else {
            i
        };
        let v = self.samples[a];
        if i == next
            || next == self.times.len()
            || t - self.times[i] <= tolerance
            || self.mode == Mode::Step
        {
            return v;
        }
        let dt = self.times[next] - self.times[i];
        let u = (t - self.times[i]) / dt;
        if self.mode == Mode::Cubic {
            // Hermite tangents are derivatives per second, including for
            // rotations. Normalize the four-component result in local().
            let h = u * u * (3. - 2. * u);
            let out = self.samples[a + 1] * (dt * u * (1. - u) * (1. - u));
            let incoming = self.samples[a + 2] * (dt * u * u * (u - 1.));
            return v.lerp(self.samples[a + 3], h) + out + incoming;
        }
        let w = self.samples[next];
        if rotation {
            let q = Quat::from_vec4(v).normalize();
            let r = Quat::from_vec4(w).normalize();
            Vec4::from(q.slerp(r, u))
        } else {
            v.lerp(w, u)
        }
    }
}

#[derive(Default)]
struct Channels {
    translation: Option<Track>,
    rotation: Option<Track>,
    scale: Option<Track>,
}

struct Clip {
    name: Option<String>,
    duration: f32,
    count: usize,
    channels: HashMap<usize, Channels>,
}

impl Reader<'_> {
    pub(super) fn motion(&self) -> Result<Motion> {
        let mut motion = Motion::default();
        let mut budget = 131_072;
        let mut channels = 0;
        if self.doc.animations.len() > 64 {
            return Err("GLB exceeds 64 animation clips".into());
        }
        for (i, def) in self.doc.animations.iter().enumerate() {
            channels += def.channels.len();
            if def.channels.is_empty()
                || channels > 4096
                || def.samplers.len() > 4096
                || def.name.as_ref().is_some_and(|s| s.len() > 256)
            {
                return Err(format!(
                    "clip {i}: use 1..4096 channels (4096 total), at most 4096 samplers and names up to 256 bytes"
                ));
            }
            let mut clip = Clip {
                name: def.name.clone(),
                duration: 0.,
                count: def.channels.len(),
                channels: HashMap::new(),
            };
            for (k, channel) in def.channels.iter().enumerate() {
                self.channel(&mut clip, def, channel, &mut budget)
                    .map_err(|e| format!("clip {i} channel {k}: {e}"))?;
            }
            motion.clips.push(clip);
        }
        Ok(motion)
    }

    fn channel(
        &self,
        clip: &mut Clip,
        def: &Definition,
        channel: &Channel,
        budget: &mut usize,
    ) -> Result<()> {
        let id = channel.target.node.ok_or("missing target node")?;
        let node = self.doc.nodes.get(id).ok_or("target node out of range")?;
        if node.matrix.is_some() {
            return Err(format!(
                "node {id}: animate translation, rotation or scale without a matrix"
            ));
        }
        let path = channel.target.path.as_str();
        let channels = clip.channels.entry(id).or_default();
        let slot = match path {
            "translation" => &mut channels.translation,
            "rotation" => &mut channels.rotation,
            "scale" => &mut channels.scale,
            _ => return Err("only rigid object transforms are supported. Export without shape keys or animation extensions".into()),
        };
        if slot.is_some() {
            return Err(format!("duplicate {path} for node {id}"));
        }
        let sampler = def
            .samplers
            .get(channel.sampler)
            .ok_or("sampler index out of range")?;
        let mode = match sampler.interpolation.as_deref().unwrap_or("LINEAR") {
            "STEP" => Mode::Step,
            "LINEAR" => Mode::Linear,
            "CUBICSPLINE" => Mode::Cubic,
            _ => return Err("use LINEAR, STEP or CUBICSPLINE interpolation".into()),
        };
        let input = self.stream(sampler.input, "animation time")?;
        let output = self.stream(sampler.output, path)?;
        let cubic = mode == Mode::Cubic;
        if output.count != input.count * if cubic { 3 } else { 1 } || (cubic && input.count < 2) {
            return Err(format!(
                "mismatched {path} key counts or too few cubic keys"
            ));
        }
        // Charge each use, even when channels alias the same binary views.
        *budget = budget
            .checked_sub(output.count)
            .ok_or("GLB exceeds 131072 animation output elements including tangents")?;
        let mut times = Vec::with_capacity(input.count);
        for i in 0..input.count {
            let [time] = input.components(i);
            if !(0.0..=3600.).contains(&time) || times.last().is_some_and(|&t| t >= time) {
                return Err(format!(
                    "key {i}: expected strictly increasing finite times in 0..3600s"
                ));
            }
            times.push(time);
        }
        let end = times[times.len() - 1];
        let acc = &self.doc.accessors[sampler.input];
        if acc.min.as_deref() != Some(&[times[0]][..]) || acc.max.as_deref() != Some(&[end][..]) {
            return Err("animation time accessor needs matching min and max".into());
        }
        clip.duration = clip.duration.max(end);
        let mut samples = Vec::with_capacity(output.count);
        for k in 0..output.count {
            let value = if path == "rotation" {
                Vec4::from_array(output.components(k))
            } else {
                output.vec3(k).extend(0.)
            };
            if !value.is_finite() || value.abs().max_element() > 1e8 {
                return Err(format!(
                    "invalid {path} value or tangent {k}, expected finite components within ±1e8"
                ));
            }
            if !cubic || k % 3 == 1 {
                if path == "rotation" && (value.length_squared() - 1.).abs() > 0.002 {
                    return Err(format!("invalid rotation quaternion {k}"));
                }
                if path == "scale" && value.truncate().abs().min_element() == 0. {
                    return Err(format!(
                        "singular scale {k}. Use layer opacity to hide the model"
                    ));
                }
            }
            samples.push(value);
        }
        *slot = Some(Track {
            times,
            samples,
            mode,
        });
        Ok(())
    }
}

struct PoseNode {
    id: usize,
    parent: Option<usize>,
    rest: Mat4,
    translation: Vec3,
    rotation: Quat,
    scale: Vec3,
}

impl PoseNode {
    fn local(&self, clip: Option<&Clip>, t: f32, tolerance: f32) -> Result<Mat4> {
        let Some(ch) = clip.and_then(|c| c.channels.get(&self.id)) else {
            return Ok(self.rest);
        };
        let translation = ch
            .translation
            .as_ref()
            .map_or(self.translation, |a| a.at(t, false, tolerance).truncate());
        let scale = ch
            .scale
            .as_ref()
            .map_or(self.scale, |a| a.at(t, false, tolerance).truncate());
        let rotation = if let Some(track) = &ch.rotation {
            Quat::from_vec4(
                track
                    .at(t, true, tolerance)
                    .try_normalize()
                    .ok_or_else(|| {
                        format!("node {}: invalid interpolated rotation at {t}s", self.id)
                    })?,
            )
        } else {
            self.rotation
        };
        Ok(Mat4::from_scale_rotation_translation(
            scale,
            rotation,
            translation,
        ))
    }
}

struct Basis {
    matrix: Mat4,
    normal: Mat3,
    mirror: bool,
}
impl Basis {
    fn new(matrix: Mat4, id: usize, t: f32) -> Result<Self> {
        let linear = Mat3::from_mat4(matrix);
        let det = linear.determinant();
        if !matrix.is_finite() || !det.is_finite() || det.abs() < 1e-24 {
            return Err(format!(
                "node {id}: invalid or singular transform at {t}s. Avoid zero scale"
            ));
        }
        Ok(Self {
            matrix,
            normal: linear.inverse().transpose(),
            mirror: det < 0.,
        })
    }

    fn corners(&self, mut vertices: [Vertex; 3]) -> Result<[Vertex; 3]> {
        for v in &mut vertices {
            v.p = self.matrix.transform_point3(v.p);
            v.n = (self.normal * v.n)
                .try_normalize()
                .ok_or("invalid transformed GLB normal")?;
            if !v.p.is_finite() || v.p.abs().max_element() > 1e8 {
                return Err("animated GLB position exceeds ±1e8".into());
            }
        }
        if self.mirror {
            vertices.swap(1, 2);
        }
        Ok(vertices)
    }
}

#[derive(Default)]
pub(in crate::render::mesh) struct Motion {
    clips: Vec<Clip>,
    nodes: Vec<PoseNode>,
    owners: Vec<u16>,
    pub(in crate::render::mesh) rest_bounds: Option<(Vec3, Vec3)>,
}

impl Motion {
    pub(super) fn push(
        &mut self,
        id: usize,
        parent: Option<usize>,
        node: &Node,
        rest: Mat4,
    ) -> usize {
        let index = self.nodes.len();
        self.nodes.push(PoseNode {
            id,
            parent,
            rest,
            translation: node.translation.unwrap_or_default().into(),
            rotation: Quat::from_array(node.rotation.unwrap_or([0., 0., 0., 1.])).normalize(),
            scale: node.scale.unwrap_or([1.; 3]).into(),
        });
        index
    }

    pub(super) fn bind(&mut self, end: usize, node: usize) {
        self.owners.resize(end, node as u16);
    }

    pub(in crate::render::mesh) fn info(&self) -> Value {
        Value::Array(
            self.clips
                .iter()
                .enumerate()
                .map(|(index, c)| {
                    json!({
                        "index":index,"name":c.name,"duration_s":c.duration,"channels":c.count
                    })
                })
                .collect(),
        )
    }

    pub(in crate::render::mesh) fn select(
        &self,
        layer: &crate::scene::Layer,
    ) -> Result<Option<usize>> {
        layer.mesh_clip(self.clips.iter().map(|c| c.name.as_deref()))
    }

    pub(super) fn fit(&mut self, faces: &mut [Face]) -> Result<()> {
        let mut lo = Vec3::INFINITY;
        let mut hi = Vec3::NEG_INFINITY;
        let mut area = 0.;
        let rest = self.frame(None, 0., 0.)?;
        for (i, face) in faces.iter_mut().enumerate() {
            let points = rest.corners(i, face.corners)?.map(|v| v.p);
            for p in points {
                lo = lo.min(p);
                hi = hi.max(p);
            }
            let [a, b, c] = points;
            area += f64::from((b - a).cross(c - a).length());
            face.cumulative = area;
        }
        if area <= 0. {
            return Err("no non-degenerate triangles in the GLB rest pose".into());
        }
        self.rest_bounds = Some((lo, hi));
        Ok(())
    }

    pub(in crate::render::mesh) fn frame(
        &self,
        index: Option<usize>,
        t: f32,
        tolerance: f32,
    ) -> Result<Frame<'_>> {
        let clip = index.map(|i| &self.clips[i]);
        let mut palette: Vec<Basis> = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            let parent = node.parent.map_or(Mat4::IDENTITY, |i| palette[i].matrix);
            palette.push(Basis::new(
                parent * node.local(clip, t, tolerance)?,
                node.id,
                t,
            )?);
        }
        Ok(Frame {
            palette,
            owners: &self.owners,
        })
    }

    // A spark samples only its triangle and the ancestor chain (at most 64
    // nodes). It never rebuilds the mesh or iterates over unrelated tracks.
    pub(in crate::render::mesh) fn birth(
        &self,
        index: Option<usize>,
        t: f32,
        face: usize,
        vertices: [Vertex; 3],
    ) -> Result<[Vertex; 3]> {
        if self.nodes.is_empty() {
            return Ok(vertices);
        }
        let clip = index.map(|i| &self.clips[i]);
        let owner = usize::from(self.owners[face]);
        let matrix = self.world(owner, clip, t)?;
        Basis::new(matrix, self.nodes[owner].id, t)?.corners(vertices)
    }

    fn world(&self, index: usize, clip: Option<&Clip>, t: f32) -> Result<Mat4> {
        let node = &self.nodes[index];
        let parent = match node.parent {
            Some(p) => self.world(p, clip, t)?,
            None => Mat4::IDENTITY,
        };
        Ok(parent * node.local(clip, t, 0.)?)
    }
}

pub(in crate::render::mesh) struct Frame<'a> {
    palette: Vec<Basis>,
    owners: &'a [u16],
}
impl Frame<'_> {
    pub(in crate::render::mesh) fn corners(
        &self,
        i: usize,
        vertices: [Vertex; 3],
    ) -> Result<[Vertex; 3]> {
        if self.owners.is_empty() {
            return Ok(vertices);
        }
        self.palette[usize::from(self.owners[i])].corners(vertices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quaternion_short_arc_and_time_scaled_cubic_tangents() {
        let rotation = Track {
            times: vec![0., 1.],
            samples: vec![Vec4::W, -Vec4::from(Quat::from_rotation_z(2.))],
            mode: Mode::Linear,
        };
        assert!(
            rotation
                .at(0.25, true, 0.)
                .abs_diff_eq(Vec4::from(Quat::from_rotation_z(0.5)), 1e-6)
        );
        let spline = Track {
            times: vec![1., 3.],
            samples: vec![
                Vec4::ZERO,
                Vec4::X,
                Vec4::Y * 2.,
                -Vec4::Z,
                Vec4::Z,
                Vec4::ZERO,
            ],
            mode: Mode::Cubic,
        };
        assert_eq!(spline.at(2., false, 0.), Vec4::new(0.5, 0.5, 0.75, 0.));
        assert_eq!(spline.at(0., false, 0.), Vec4::X);
        assert_eq!(spline.at(4., false, 0.), Vec4::Z);
    }

    #[test]
    fn mark_relative_step_uses_the_new_value_on_contact() {
        let doc = crate::scene::Document::parse(
            "scene Test fps=30\nmark hit 1s\nmesh v path=v.glb at=hit-280ms",
        )
        .unwrap();
        let scene = crate::scene::Scene::compile(&doc, Path::new(".")).unwrap();
        let layer = &scene.layers[0];
        let step = Track {
            times: vec![0., 0.28],
            samples: vec![Vec4::X, Vec4::Y],
            mode: Mode::Step,
        };
        let sample = |t| {
            let (seconds, tolerance) = layer.mesh_time(t);
            step.at(seconds, false, tolerance)
        };
        assert_eq!(sample(1. - 0.00001), Vec4::X);
        assert_eq!(sample(1.), Vec4::Y);
        assert_eq!(sample(1. + 0.00001), Vec4::Y);
    }

    #[test]
    fn rescaled_normals_remain_perpendicular() {
        let basis = Basis::new(Mat4::from_scale(Vec3::new(-1., 2., 3.)), 0, 0.).unwrap();
        let [a, b, c] = basis
            .corners([Vec3::ZERO, Vec3::X, Vec3::Y + Vec3::Z].map(|p| Vertex {
                p,
                n: (Vec3::Z - Vec3::Y).normalize(),
                ..Vertex::default()
            }))
            .unwrap();
        assert!(a.n.abs_diff_eq((b.p - a.p).cross(c.p - a.p).normalize(), 1e-6));
    }
}
