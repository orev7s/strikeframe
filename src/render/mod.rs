//! CPU renderer. The only clock is the supplied timestamp.
mod canvas;
mod hdr;
mod lighting;
pub use hdr::{HdrFrame, HdrRenderer};
mod mesh;
pub use mesh::{GlbFootprint, asset_info};
mod particles;
mod paths;
mod plate;
pub use plate::checked_plate_png;
mod post;
#[cfg(test)]
mod regression;
mod surfaces;
mod volumes;

use crate::scene::{Backdrop, Blend, Kind, Layer, Plane, Result, Scene};
use canvas::Canvas;
use glam::{Vec2, Vec3, Vec4, vec2, vec3};
use serde::Serialize;
use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, OnceLock},
};
use strike_flow::Flow;
use strike_stage::{Camera, Stage};

/// Samples per output frame, and shutter duration as a fraction of a frame.
#[derive(Copy, Clone, Debug)]
pub struct View {
    pub size: (u32, u32),
    pub bg: Backdrop,
    pub reverse: bool,
    pub samples: u32,
    pub shutter: f32,
}
impl View {
    pub fn new(s: &Scene) -> Self {
        Self {
            size: s.size,
            bg: s.bg,
            reverse: false,
            samples: 1,
            shutter: 0.55,
        }
    }
    pub fn validate(&self) -> Result<()> {
        let (w, h) = self.size;
        if !(1..=16).contains(&self.samples) || !(0.0..=1.).contains(&self.shutter) {
            return Err("samples must be 1..16 and shutter 0..1".into());
        }
        if !(16..=4096).contains(&w) || !(16..=4096).contains(&h) || w * h > 9_000_000 {
            return Err("bad dimensions (16..4096 per axis, up to 9 MP)".into());
        }
        if let Backdrop::Solid(rgb) = self.bg
            && (!rgb.is_finite() || rgb.min_element() < 0. || rgb.max_element() > 1.)
        {
            return Err("background RGB must be finite and in 0..1".into());
        }
        Ok(())
    }
}

struct Plate {
    cam: Camera,
    stage: Option<Stage>,
    // Only needed on clear/solid exports with explicit stage-object masks.
    reference_ids: [OnceLock<Vec<u8>>; 2],
    colors: Vec<Vec4>,
    clean: Vec<u8>,
    encoded: Option<Vec<u8>>,
    size: (u32, u32),
    bg: Backdrop,
    reverse: bool,
}
impl Plate {
    fn new(view: View) -> Self {
        let mut plate = Self::linear(view);
        let colors = &plate.colors;
        plate.clean = match view.bg {
            Backdrop::Plate => Vec::new(),
            Backdrop::Clear => vec![0; colors.len() * 4],
            Backdrop::Solid(_) => post::encode(&colors[..1], view.bg).repeat(colors.len()),
            _ => post::encode(colors, view.bg),
        };
        plate
    }

    fn linear(view: View) -> Self {
        let (w, h) = view.size;
        let cam = Camera::new(w, h, view.reverse);
        let mut stage = view
            .bg
            .is_stage()
            .then(|| cam.render(view.bg == Backdrop::Blocky));
        let colors: Vec<_> = match stage.as_mut() {
            Some(s) => std::mem::take(&mut s.rgb)
                .into_iter()
                .map(|v| Vec3::from_array(v).extend(1.))
                .collect(),
            None => vec![
                if let Backdrop::Solid(c) = view.bg {
                    c.extend(1.)
                } else {
                    Vec4::ZERO
                };
                (w * h) as usize
            ],
        };
        Self {
            cam,
            stage,
            reference_ids: Default::default(),
            colors,
            clean: Vec::new(),
            encoded: None,
            size: view.size,
            bg: view.bg,
            reverse: view.reverse,
        }
    }

    fn matches(&self, view: View) -> bool {
        self.size == view.size && self.bg == view.bg && self.reverse == view.reverse
    }

    // Use allocation capacities so a large render never pins a second
    // full-resolution set of geometry buffers between previews.
    fn cacheable_stage(&self) -> bool {
        let Some(s) = &self.stage else { return false };
        let bytes = self.colors.capacity() * size_of::<Vec4>()
            + self.clean.capacity()
            + s.depth.capacity() * size_of::<f32>()
            + (s.world.capacity() + s.normal.capacity() + s.rgb.capacity()) * size_of::<[f32; 3]>()
            + s.object.capacity();
        bytes <= 32 << 20
    }

    fn object_ids(&self, blocky: bool) -> &[u8] {
        if let Some(stage) = &self.stage {
            return &stage.object;
        }
        self.reference_ids[blocky as usize].get_or_init(|| self.cam.render(blocky).object)
    }
}

#[derive(Default)]
struct Resources {
    meshes: mesh::Cache,
    flows: HashMap<String, (volumes::FlowKey, Flow)>,
    images: HashMap<PathBuf, volumes::Texture>,
}
/// A two-entry cache for immutable procedural stages. Each entry retains at
/// most 32 MiB of pixel buffers. Images, source files, and effects stay private
/// to each engine. Clone this handle to reuse views across independent jobs.
#[derive(Default, Clone)]
pub struct StageCache(Arc<Mutex<Vec<Arc<Plate>>>>);

impl StageCache {
    fn get(&self, view: View) -> Arc<Plate> {
        if !view.bg.is_stage() {
            return Arc::new(Plate::new(view));
        }
        let lookup = |entries: &mut Vec<Arc<Plate>>| {
            let i = entries.iter().position(|p| p.matches(view))?;
            let entry = entries.remove(i);
            entries.push(entry.clone());
            Some(entry)
        };
        if let Some(entry) = lookup(&mut self.0.lock().unwrap()) {
            return entry;
        }

        // Never hold the lock across nested Rayon work. Simultaneous cold
        // misses can render independently, then converge on one allocation.
        let stage = Arc::new(Plate::new(view));
        if !stage.cacheable_stage() {
            return stage;
        }
        let mut entries = self.0.lock().unwrap();
        if let Some(entry) = lookup(&mut entries) {
            return entry;
        }
        if entries.len() == 2 {
            entries.remove(0);
        }
        entries.push(stage.clone());
        stage
    }
}

#[derive(Default)]
pub struct Engine {
    plate: Option<Arc<Plate>>,
    stages: StageCache,
    resources: Resources,
}
impl Engine {
    pub fn new() -> Self {
        Self::default()
    }
    /// Use a cache shared with other engines in the same batch.
    pub fn with_stage_cache(stages: StageCache) -> Self {
        Self {
            stages,
            ..Self::default()
        }
    }
    pub fn clear(&mut self) {
        // Other engines can safely keep using immutable stages.
        self.plate = None;
        self.resources = Resources::default();
        if Arc::strong_count(&self.stages.0) == 1 {
            self.stages.0.lock().unwrap().clear();
        }
    }
    fn prepare(&mut self, view: View) -> Result<()> {
        view.validate()?;
        if self.plate.as_ref().is_none_or(|p| !p.matches(view)) {
            self.plate = None;
            self.plate = Some(self.stages.get(view));
        }
        Ok(())
    }
    pub fn neutral(&mut self, view: View) -> Result<&[u8]> {
        self.prepare(view)?;
        let p = self.plate.as_ref().unwrap();
        if p.clean.is_empty() {
            return Err("call frame or neutral_at to select a plate frame".into());
        }
        Ok(&p.clean)
    }
    pub fn neutral_at(&mut self, scene: &Scene, time: f32, view: View) -> Result<&[u8]> {
        if !(0.0..=scene.duration).contains(&time) {
            return Err(format!("time must be between 0 and {}s", scene.duration));
        }
        self.prepare(view)?;
        let p = self.plate.as_mut().unwrap();
        if view.bg == Backdrop::Plate {
            // Only generated stages can be shared.
            Arc::get_mut(p).unwrap().load(scene, time)?;
        }
        Ok(&p.clean)
    }
    pub fn metrics(&self, rgba: &[u8]) -> Result<Metrics> {
        let p = self
            .plate
            .as_ref()
            .ok_or("render a frame before measuring")?;
        if p.clean.is_empty() || p.clean.len() != rgba.len() {
            return Err("unexpected frame size".into());
        }
        Ok(Metrics::measure(
            &p.clean,
            rgba,
            p.stage.as_ref().map(|s| s.object.as_slice()),
            p.size.0 as usize,
        ))
    }
    pub fn frame(&mut self, scene: &Scene, time: f32, view: View) -> Result<Vec<u8>> {
        if !(1..=240).contains(&scene.fps) {
            return Err("fps must be 1..240".into());
        }
        self.neutral_at(scene, time, view)?;
        let p = self.plate.as_ref().unwrap();
        let Some(buf) = self.resources.expose(scene, time, view, p)? else {
            return Ok(p.clean.clone());
        };
        let rgba = post::finish(buf, p, scene.bloom);
        if view.bg == Backdrop::Plate
            && let Some(config) = &scene.plate
        {
            return Ok(p.composite(config, time / scene.duration, rgba));
        }
        Ok(rgba)
    }
}

impl Resources {
    // Scene-linear shutter integration shared by both output paths.
    // None means the exposure contains only the untouched background.
    fn expose(
        &mut self,
        scene: &Scene,
        time: f32,
        view: View,
        p: &Plate,
    ) -> Result<Option<Vec<Vec4>>> {
        let samples = if view.shutter == 0. { 1 } else { view.samples };
        let half_spread = 0.5 * view.shutter / scene.fps as f32;
        let reach = half_spread * (1. - 1. / samples as f32);
        if scene.layers.iter().all(|l| {
            !l.visible || l.force == 0. || l.start > time + reach || l.end() <= time - reach
        }) {
            return Ok(None);
        }
        self.meshes.begin_frame();
        let mut sample = |s: u32| {
            let offset = ((s as f32 + 0.5) * 2. / samples as f32 - 1.) * half_spread;
            draw(scene, p, self, (time + offset).clamp(0., scene.duration))
        };
        let mut buf = sample(0)?;
        for s in 1..samples {
            let weight = 1. / (s + 1) as f32;
            // The incremental mean leaves all static pixels bit-exact.
            for (out, src) in buf.iter_mut().zip(sample(s)?) {
                *out += (src - *out) * weight;
            }
        }
        Ok(Some(buf))
    }
}

/// A report compares the finished image to the same camera with no effects.
#[derive(Debug, Clone, Serialize)]
pub struct Metrics {
    pub area_pct: f32,
    pub mean_delta: f32,
    pub white_pct: f32,
    pub bounds: Option<[usize; 4]>,
    pub touches_edge: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_covered_pct: Option<f32>,
}
fn r3(v: f32) -> f32 {
    (v * 1000.).round() / 1000.
}
impl Metrics {
    fn measure(clean: &[u8], rgba: &[u8], map: Option<&[u8]>, w: usize) -> Self {
        let n = rgba.len() / 4;
        let (mut lives, mut white, mut target, mut covered, mut energy) = (0, 0, 0, 0, 0u64);
        let (mut x0, mut y0, mut x1, mut y1) = (w, n / w, 0, 0);
        let mut touches_edge = false;
        for (i, (a, b)) in clean
            .as_chunks::<4>()
            .0
            .iter()
            .zip(rgba.as_chunks::<4>().0)
            .enumerate()
        {
            let d = if a[3] == 255 && b[3] == 255 {
                a[0].abs_diff(b[0])
                    .max(a[1].abs_diff(b[1]))
                    .max(a[2].abs_diff(b[2]))
            } else {
                let visible =
                    |p: &[u8; 4], k: usize| (u16::from(p[k]) * u16::from(p[3]) + 127) / 255;
                (0..3).fold(a[3].abs_diff(b[3]), |d, k| {
                    d.max(visible(a, k).abs_diff(visible(b, k)) as u8)
                })
            };
            energy += d as u64;
            if d >= 8 {
                lives += 1;
                let (x, y) = (i % w, i / w);
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
                touches_edge |= d > 48 && (x == 0 || y == 0 || x + 1 == w || y + 1 == n / w);
                if b.iter().all(|&v| v >= 250) {
                    white += 1
                }
            }
            if map.is_some_and(|m| m[i] == 2) {
                target += 1;
                if d > 96 {
                    covered += 1
                }
            }
        }
        let ratio = |a: u32| r3(100. * a as f32 / n as f32);
        Self {
            area_pct: ratio(lives),
            mean_delta: r3(energy as f32 / n as f32),
            white_pct: ratio(white),
            bounds: (lives > 0).then_some([x0, y0, x1, y1]),
            touches_edge,
            target_covered_pct: (target > 0).then(|| r3(100. * covered as f32 / target as f32)),
        }
    }
}

struct Brush<'a> {
    l: &'a Layer,
    t: f32,
    seconds: f32,
    pos: Vec3,
    to: Vec3,
    angle: f32,
    width: f32,
    r: f32,
    power: f32,
    rgb: Vec3,
    accent: Vec3,
}
impl<'a> Brush<'a> {
    fn evaluate(l: &'a Layer, time: f32) -> Self {
        let seconds = time - l.start;
        let t = (seconds / l.duration).clamp(0., 1.);
        let offset = vec3(l.offset[0].at(t), l.offset[1].at(t), l.offset[2].at(t));
        let power = l.power.at(t) * l.force.sqrt();
        Self {
            l,
            t,
            seconds,
            pos: l.pos + offset,
            to: l.to + offset,
            angle: l.angle.at(t).to_radians(),
            width: l.width.at(t),
            r: l.radius.at(t) * l.force.sqrt(),
            power,
            rgb: l.tint * power,
            accent: l.accent * power,
        }
    }
    fn light(&self, c: &mut Canvas, at: Vec3, r: f32, k: f32) {
        c.light(at, self.rgb, r, k * self.l.spill)
    }
    fn opacity(&self) -> f32 {
        let mut opacity = self.l.opacity.at(self.t);
        if self.l.fade_in > 0. {
            opacity *= smooth(0., self.l.fade_in, self.seconds)
        }
        if self.l.fade_out > 0. {
            opacity *= smooth(0., self.l.fade_out, self.l.duration - self.seconds)
        }
        opacity
    }
    fn envelope(&self, a: f32, b: f32) -> f32 {
        smooth(0., a, self.t) * smooth(1., 1. - b, self.t)
    }
}

fn draw(scene: &Scene, plate: &Plate, res: &mut Resources, time: f32) -> Result<Vec<Vec4>> {
    use Kind::*;
    volumes::prepare_flows(scene, time, res)?;
    let mut c = Canvas::new(plate);
    let mut masks = HashMap::<&str, Rc<Vec<f32>>>::new();
    let mut last_use = HashMap::new();
    let mut rig = lighting::Rig::default();
    for (i, l) in scene.layers.iter().enumerate() {
        if let Some(light) = &l.light {
            rig.prepare(i, l, light, time, c.ppu(1.))?;
        }
        if let Some(name) = &l.mask
            && l.visible
            && time >= l.start
            && time < l.end()
            && l.force > 0.
        {
            last_use.insert(name.trim_start_matches('!'), i);
        }
    }
    rig.bind(&mut c, plate.bg);
    mesh::geometry(
        &mut c,
        plate,
        scene,
        time,
        &mut res.meshes,
        &last_use,
        &mut masks,
    )?;
    for (idx, l) in scene.layers.iter().enumerate() {
        if !l.visible || time < l.start || time >= l.end() || l.force == 0. || l.kind == Mesh {
            continue;
        }
        let b = Brush::evaluate(l, time);
        c.opacity = b.opacity();
        if c.opacity <= 0. {
            continue;
        }
        c.mask = None;
        if let Some(mask) = &l.mask {
            c.invert = mask.starts_with('!');
            let name = mask.trim_start_matches('!');
            c.mask = match name {
                "floor" | "actor" | "target" | "cast" => Some(canvas::Mask::Surface {
                    ids: plate.object_ids(scene.bg == Backdrop::Blocky),
                    id: match name {
                        "floor" => 0,
                        "actor" => 1,
                        "target" => 2,
                        _ => 3,
                    },
                }),
                _ => {
                    let matte = if last_use.get(name) == Some(&idx) {
                        masks.remove(name)
                    } else {
                        masks.get(name).cloned()
                    };
                    matte.map(canvas::Mask::Layer)
                }
            };
            // An inactive layer has an empty matte, or full coverage if inverted.
            if c.mask.is_none() && !c.invert {
                continue;
            }
        }
        c.matte = last_use
            .contains_key(l.id.as_str())
            .then(|| vec![0.; c.w * c.h]);
        c.blend = l.blend;
        c.bias = l.bias;
        match l.kind {
            Mesh => unreachable!("handled by geometry pass"),
            Slash | Trail | Beam => paths::ribbon(&mut c, &b),
            Bolt | Cracks => paths::lightning(&mut c, &b),
            Sparks | Dust | Shards | Vortex => particles::spray(&mut c, &b),
            Light if l.light.is_some() => rig.draw(&mut c, idx, &l.id)?,
            Flash | Halo | Rays | Wave | Ring | Seal | Light => surfaces::geometry(&mut c, &b),
            Orb | Portal | Warp => surfaces::plasma(&mut c, &b),
            Fire | Smoke | Ink | Sprite | Field => volumes::paint(&mut c, &b, res, &scene.base)?,
        }
        if c.over_budget() {
            return Err(format!(
                "{}: sample exceeds the raster work limit. Reduce count, radius or width",
                l.id
            ));
        }
        if let Some(matte) = c.matte.take() {
            masks.insert(&l.id, Rc::new(matte));
        }
    }
    Ok(c.pix)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    if a == b {
        return if x >= b { 1. } else { 0. };
    }
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn turn(a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    vec2(c, s)
}
#[derive(Clone)]
struct Random(u64);
impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 40) as f32 / 16777216.
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
    fn signed(&mut self) -> f32 {
        self.range(-1., 1.)
    }
}
fn noise(x: f32, y: f32, seed: u64) -> f32 {
    let (u, v) = (x.floor(), y.floor());
    let (a, b) = (smooth(0., 1., x - u), smooth(0., 1., y - v));
    let rand = |i: i32, j: i32| {
        Random(
            seed ^ (u as i32).wrapping_add(i) as u64
                ^ (v as i32).wrapping_add(j).wrapping_mul(362437) as u64,
        )
        .next()
    };
    (1. - b) * (rand(0, 0) * (1. - a) + rand(1, 0) * a)
        + b * (rand(0, 1) * (1. - a) + rand(1, 1) * a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Document;

    fn compile(src: &str) -> Scene {
        let text = format!("scene test fps=24 size=127x83 dur=2s bg=clear bloom=0\n{src}");
        Scene::compile(&Document::parse(&text).unwrap(), Path::new(".")).unwrap()
    }
    fn sample(frame: &[u8], idx: usize) -> [u8; 4] {
        frame.as_chunks::<4>().0[idx]
    }
    fn at_target(view: View) -> usize {
        let (w, h) = view.size;
        let [x, y, _] = Camera::new(w, h, view.reverse).project([-1.7, 1., 0.]);
        y as usize * w as usize + x as usize
    }
    #[test]
    fn reject_bad_view_time_or_metric_dimensions() {
        let s = compile("");
        let mut e = Engine::new();
        let mut v = View::new(&s);
        assert!(e.metrics(&[]).is_err());
        assert!(e.frame(&s, f32::NAN, v).is_err());
        assert!(e.frame(&s, 2.1, v).is_err());
        assert!(e.frame(&s, -0.001, v).is_err());
        assert_eq!(e.neutral(v).unwrap().len(), 127 * 83 * 4);
        assert!(e.metrics(&[]).is_err());
        v.samples = 17;
        assert!(e.frame(&s, 0., v).is_err());
        v.samples = 1;
        v.shutter = f32::NAN;
        assert!(e.frame(&s, 0., v).is_err());
        v.shutter = 0.;
        v.size = (4096, 4096);
        assert!(e.neutral(v).is_err());
    }
    #[test]
    fn transparent_coverage_metrics_and_shutter_sampling() {
        let s = compile("field square expr=1 at=6f dur=3f color=000 blend=over");
        let mut e = Engine::new();
        let mut v = View::new(&s);
        let i = at_target(v);
        let active = e.frame(&s, 0.25, v).unwrap();
        assert_eq!(sample(&active, i), [0, 0, 0, 255]);
        assert!(e.metrics(&active).unwrap().area_pct > 0.);
        assert_eq!(e.frame(&s, 9. / 24., v).unwrap(), e.neutral(v).unwrap());
        v.samples = 8;
        v.shutter = 1.;
        let averaged = e.frame(&s, 0.25, v).unwrap();
        assert_eq!(sample(&averaged, i), [0, 0, 0, 128]);
        v.shutter = 0.;
        assert_eq!(e.frame(&s, 0.25, v).unwrap(), active);
        v.bg = Backdrop::Stage;
        v.samples = 7;
        v.shutter = 1.;
        assert_eq!(e.frame(&s, 0.1, v).unwrap(), e.neutral(v).unwrap());
    }
    #[test]
    fn object_masks_work_with_both_cameras_and_clear_exports() {
        let s = compile("field tint expr=1 color=902040 blend=over bias=20 radius=32 mask=target");
        let mut e = Engine::new();
        for reverse in [false, true] {
            let v = View {
                reverse,
                ..View::new(&s)
            };
            let ids = Camera::new(v.size.0, v.size.1, reverse)
                .render(false)
                .object;
            let rgba = e.frame(&s, 0.5, v).unwrap();
            assert_eq!(sample(&rgba, at_target(v)), [144, 32, 64, 255]);
            let staged = View {
                bg: Backdrop::Stage,
                ..v
            };
            let before = e.neutral(staged).unwrap().to_vec();
            let after = e.frame(&s, 0.5, staged).unwrap();
            for (i, &id) in ids.iter().enumerate() {
                assert_eq!(sample(&rgba, i)[3] > 0, id == 2);
                if id != 2 {
                    assert_eq!(sample(&before, i), sample(&after, i));
                }
            }
            assert!(e.metrics(&after).unwrap().target_covered_pct.is_some());
        }
    }
    #[test]
    fn layer_masks_preserve_opacity_and_invert_missing_mattes() {
        for (inv, expected, late) in [("", 64, 0), ("!", 191, 255)] {
            let s = compile(&format!(
                "field m expr=1 opacity=.25 color=000 dur=400ms\nfield b expr=1 mask={inv}m blend=over color=55aacc"
            ));
            let mut e = Engine::new();
            let v = View::new(&s);
            let i = at_target(v);
            assert_eq!(
                sample(&e.frame(&s, 0.1, v).unwrap(), i),
                [85, 170, 204, expected]
            );
            assert_eq!(sample(&e.frame(&s, 0.5, v).unwrap(), i)[3], late);
        }
    }
    #[test]
    fn depth_bias_and_local_spill() {
        let mut s = compile("field patch expr=1 color=be3242 blend=over bias=0");
        let mut e = Engine::new();
        let v = View {
            bg: Backdrop::Stage,
            ..View::new(&s)
        };
        let i = at_target(v);
        let neutral = e.neutral(v).unwrap().to_vec();
        assert_eq!(
            sample(&e.frame(&s, 0.4, v).unwrap(), i),
            sample(&neutral, i)
        );
        s.layers[0].bias = 2.;
        assert_eq!(sample(&e.frame(&s, 0.4, v).unwrap(), i), [190, 50, 66, 255]);
        let s = compile("light rim spill=1.5 radius=2 mask=target");
        let lit = e.frame(&s, 0.1, v).unwrap();
        assert_ne!(lit, neutral);
        assert_eq!(sample(&lit, 0), sample(&neutral, 0));
        assert_eq!(e.frame(&s, 1., v).unwrap(), neutral);
    }
    #[test]
    fn glow_is_local_and_additive_alpha_reconstructs_black() {
        let mut s = compile("field star expr=\"4*smoothstep(.16,.1,r)\" color=ef6932 radius=1.2");
        let mut e = Engine::new();
        let v = View::new(&s);
        let raw = e.frame(&s, 0.3, v).unwrap();
        let area = e.metrics(&raw).unwrap().area_pct;
        s.bloom = 0.85;
        let lit = e.frame(&s, 0.3, v).unwrap();
        assert!(e.metrics(&lit).unwrap().area_pct > area);
        let black = e
            .frame(
                &s,
                0.3,
                View {
                    bg: Backdrop::Solid(Vec3::ZERO),
                    ..v
                },
            )
            .unwrap();
        for (p, q) in lit.as_chunks::<4>().0.iter().zip(black.as_chunks::<4>().0) {
            if p[3] == 0 {
                assert_eq!(*p, [0; 4]);
            }
            for k in 0..3 {
                let value = ((u32::from(p[k]) * u32::from(p[3]) + 127) / 255) as u8;
                assert!(value.abs_diff(q[k]) <= 1);
            }
        }
        assert_eq!(e.frame(&s, 1.5, v).unwrap(), e.neutral(v).unwrap());
    }
    #[test]
    fn fluid_seek_is_order_independent_and_rebuilds_on_change() {
        let mut s = compile("fire plume grid=32 dur=1s pos=center");
        let mut e = Engine::new();
        let v = View::new(&s);
        let first = e.frame(&s, 0.35, v).unwrap();
        assert!(e.metrics(&first).unwrap().area_pct > 0.);
        e.frame(&s, 0.91, v).unwrap();
        assert_eq!(e.frame(&s, 0.35, v).unwrap(), first);
        s.layers[0].wind = 1.;
        let changed = e.frame(&s, 0.35, v).unwrap();
        assert_ne!(changed, first);
        e.clear();
        assert_eq!(e.frame(&s, 0.35, v).unwrap(), changed);
    }
    #[test]
    fn sprite_filtering_and_asset_errors() {
        let mut s = compile("sprite sample path=asset.png opacity=.5");
        let mut e = Engine::new();
        let v = View::new(&s);
        let path = std::env::temp_dir().join(format!(
            "strikeframe-sprite-test-{}.png",
            std::process::id()
        ));
        s.layers[0].path = Some(path.to_string_lossy().into_owned());
        strike_media::png(&path, 1, 1, &[183, 76, 12, 128]).unwrap();
        let rgba = e.frame(&s, 0.5, v).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(sample(&rgba, at_target(v)), [183, 76, 12, 64]);
        assert!(e.frame(&s, 0.5, v).unwrap_err().contains("sample"));
    }

    #[test]
    fn exact_translucent_white_and_solid_srgb() {
        let s = compile("field white expr=1 color=fff blend=over opacity=.25");
        let v = View::new(&s);
        let mut e = Engine::new();
        assert_eq!(
            sample(&e.frame(&s, 0.5, v).unwrap(), at_target(v)),
            [255, 255, 255, 64]
        );
        let solid = View {
            bg: Backdrop::parse("#ff7722").unwrap(),
            ..v
        };
        assert_eq!(sample(e.neutral(solid).unwrap(), 0), [255, 119, 34, 255]);
    }
    #[test]
    fn bounding_box_budget_and_offscreen_clipping() {
        let p = Plate::new(View::new(&compile("")));
        let c = Canvas::new(&p);
        let lo = Vec2::splat(-1e9);
        let hi = Vec2::splat(1e9);
        for _ in 0..20_000 {
            c.bounds(hi, hi + 1.);
        }
        assert!(!c.over_budget());
        for _ in 0..20_000 {
            c.bounds(lo, hi);
        }
        assert!(c.over_budget());
        assert_eq!(c.bounds(lo, hi), (0, 0, 0, 0));
    }
}
