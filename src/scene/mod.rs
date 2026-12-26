//! Compact authoring language, strict validation and named time anchors.
mod layer;
mod light;
mod plate;
mod source;
mod values;

use glam::Vec3;
pub use layer::{Blend, COMMON, Kind, Layer, Plane, VISUALS};
pub use light::{LightType, StudioLight};
pub(crate) use plate::MAX_PNG_BYTES;
pub use plate::{MAX_PLATE_BYTES, MAX_PLATE_FRAMES, Plate};
use serde_json::{Value, json};
pub use source::{Document, Row, split};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};
use strike_sound::Cue;
pub use values::{Track, color, point, seconds, size, uint};
use values::{boolean, moment, number, resolve};
pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Backdrop {
    Stage,
    Blocky,
    Clear,
    Plate,
    Solid(Vec3),
}
impl Backdrop {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "stage" => Ok(Self::Stage),
            "blocky" => Ok(Self::Blocky),
            "plate" => Ok(Self::Plate),
            "clear" | "transparent" => Ok(Self::Clear),
            "black" => Ok(Self::Solid(Vec3::ZERO)),
            _ => color(s).map(Self::Solid),
        }
    }
    pub fn is_stage(self) -> bool {
        matches!(self, Self::Stage | Self::Blocky)
    }
    pub fn has_alpha(self) -> bool {
        matches!(self, Self::Clear | Self::Plate)
    }
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub name: String,
    pub base: PathBuf,
    pub size: (u32, u32),
    pub fps: u32,
    pub duration: f32,
    pub bg: Backdrop,
    pub plate: Option<Plate>,
    pub bloom: f32,
    pub seed: u64,
    pub marks: BTreeMap<String, f32>,
    pub layers: Vec<Layer>,
    pub sounds: Vec<Cue>,
    pub warnings: Vec<String>,
}

// The fluid checkpoints use about 220 bytes per cell at maximum occupancy.
pub(crate) const MAX_FLOW_CELLS: usize = 12 * 256 * 256;

/// Built-in point names available before a scene defines its own.
pub fn anchors() -> HashMap<String, Vec3> {
    let actor = Vec3::from_array(strike_stage::ACTOR);
    let target = Vec3::from_array(strike_stage::TARGET);
    let floor = Vec3::Y * 0.02;
    [
        ("actor", actor + Vec3::Y),
        ("target", target + Vec3::Y),
        ("center", Vec3::Y),
        ("floor", floor),
        ("foot", target + floor),
        ("base", actor + floor),
    ]
    .into_iter()
    .map(|(name, point)| (name.to_owned(), point))
    .collect()
}

impl Scene {
    pub fn compile(doc: &Document, base: &Path) -> Result<Self> {
        let mut rows = doc.rows.clone();
        let mut variables = HashMap::new();
        for row in doc.rows.iter().filter(|r| r.kind == "let") {
            variables.insert(
                row.id.as_str(),
                row.value("value").ok_or("let needs a value")?,
            );
        }
        // Support aliases and forward references without recursive expansion.
        let mut expanded_bytes = 0;
        for row in &mut rows {
            for v in row.args.values_mut() {
                let mut value = v.as_str();
                let mut hops = 0;
                while let Some(id) = value.strip_prefix('$') {
                    value = variables
                        .get(id)
                        .ok_or_else(|| format!("line {}: missing variable '{id}'", row.line))?;
                    hops += 1;
                    if hops > variables.len() {
                        return Err(format!(
                            "line {}: circular variable reference '{id}'",
                            row.line
                        ));
                    }
                }
                expanded_bytes += value.len();
                if expanded_bytes > 1_048_576 {
                    return Err("expanded scene values exceed 1 MiB".into());
                }
                if hops > 0 {
                    *v = value.to_owned()
                }
            }
        }
        let head = rows
            .first()
            .filter(|r| r.kind == "scene")
            .ok_or("missing scene header")?;
        head.keys(&["name", "size", "fps", "dur", "bg", "bloom", "seed"])?;
        let fps = uint("fps", head.arg("fps", "60"), 1, 240)?;
        let duration = seconds(head.arg("dur", "2s"), fps)?;
        if !(0.01..=60.).contains(&duration) {
            return Err("scene dur must be 10ms to 60s".into());
        }
        let marks = resolve(&rows, fps, duration)?;
        let seed = head
            .arg("seed", "1")
            .parse::<u64>()
            .map_err(|_| "seed must be a nonnegative integer")?;
        let mut plates = rows.iter().filter(|r| r.kind == "plate");
        let plate = plates
            .next()
            .map(|r| Plate::parse(r, fps).map_err(|e| format!("line {} ({}): {e}", r.line, r.id)))
            .transpose()?;
        if let Some(row) = plates.next() {
            return Err(format!("line {}: use only one plate per scene", row.line));
        }
        let bg = Backdrop::parse(head.arg("bg", if plate.is_some() { "plate" } else { "stage" }))?;
        if plate.is_some() && bg != Backdrop::Plate {
            return Err(
                "remove scene bg= when using a plate. Use --transparent for raw effects".into(),
            );
        }
        if bg == Backdrop::Plate && plate.is_none() {
            return Err("bg=plate requires a plate row, e.g. plate back path=shot.png".into());
        }
        let mut scene = Self {
            name: head.value("name").ok_or("scene needs a name")?.into(),
            size: size(head.arg("size", "900x600"))?,
            base: base.to_owned(),
            fps,
            duration,
            bg,
            plate,
            bloom: head.val("bloom", 0.65, 0., 3.)?,
            seed,
            marks,
            layers: vec![],
            sounds: vec![],
            warnings: vec![],
        };
        let mut points = anchors();
        for row in &rows {
            if row.kind == "point" {
                let v = point(row.value("pos").ok_or("point needs a position")?, &points)
                    .map_err(|e| format!("line {}: {e}", row.line))?;
                if points.insert(row.id.clone(), v).is_some() {
                    return Err(format!(
                        "line {}: point '{}' is already defined",
                        row.line, row.id
                    ));
                }
            }
        }
        let mut masks: HashSet<String> = ["actor", "target", "floor", "cast"]
            .into_iter()
            .map(String::from)
            .collect();
        let mut used_masks = HashSet::new();
        let mut total_particles = 0;
        for row in &rows[1..] {
            if matches!(row.kind.as_str(), "let" | "mark" | "point" | "plate") {
                continue;
            }
            let ctx = |e: String| format!("line {} ({}): {e}", row.line, row.id);
            let start = scene.time(row.arg("at", "0")).map_err(ctx)?;
            let default = match row.kind.as_str() {
                "flash" => "100ms",
                "bolt" => "270ms",
                "sparks" | "shards" => "700ms",
                "wave" => "400ms",
                "slash" | "trail" => "420ms",
                "sfx" => "600ms",
                _ => "1s",
            };
            let dur = seconds(row.arg("dur", default), fps).map_err(ctx)?;
            if start < -0.000001 || start >= duration {
                return Err(ctx(format!(
                    "start {start:.6}s is outside [0, {duration}s)"
                )));
            }
            let start = start.max(0.);
            if !(0.00002..=120.).contains(&dur) {
                return Err(ctx("dur must be positive and at most 120s".into()));
            }
            let seed = row.seed(seed).map_err(ctx)?;
            if row.kind == "sfx" {
                let cue = parse_cue(row, start, dur, seed, fps).map_err(ctx)?;
                if !boolean(row.arg("mute", "false")).map_err(ctx)?
                    && row.val("force", 1., 0., 4.).map_err(ctx)? > 0.
                {
                    scene.sounds.push(cue)
                }
            } else {
                let layer =
                    Layer::parse_at_fps(row, start, dur, seed, &points, fps).map_err(ctx)?;
                if let Some(mask) = &layer.mask {
                    let id = mask.strip_prefix('!').unwrap_or(mask);
                    if !masks.contains(id) {
                        return Err(ctx(format!(
                            "mask '{id}' must name an earlier layer, actor, target, cast, or floor"
                        )));
                    }
                    used_masks.insert(id.to_string());
                }
                if !masks.insert(row.id.clone()) {
                    return Err(ctx("id conflicts with a reserved mask name".into()));
                }
                if start + dur > duration + 0.00001 && layer.visible {
                    scene.warnings.push(format!(
                        "{}: tail trimmed by {}ms",
                        row.id,
                        ((start + dur - duration) * 1000.).round()
                    ));
                }
                total_particles += layer.count;
                scene.layers.push(layer);
            }
        }
        let flows: Vec<_> = scene
            .layers
            .iter()
            .filter(|l| {
                l.visible && l.force > 0. && matches!(l.kind, Kind::Fire | Kind::Smoke | Kind::Ink)
            })
            .collect();
        for onset in &flows {
            let cells: usize = flows
                .iter()
                .filter(|l| l.start <= onset.start && l.end() > onset.start)
                .map(|l| l.grid * l.grid)
                .sum();
            if cells > MAX_FLOW_CELLS {
                return Err(format!(
                    "{}: over {MAX_FLOW_CELLS} simultaneous fluid cells. Reduce grid or stagger layers",
                    onset.id
                ));
            }
        }
        if total_particles > 100_000 {
            return Err("over 100000 particles in a single shot".into());
        }
        if used_masks.len() > 16 {
            return Err("up to 16 different masks per shot".into());
        }
        if scene.sounds.len() > 96 {
            return Err("up to 96 sound cues per shot".into());
        }
        Ok(scene)
    }
    pub fn time(&self, s: &str) -> Result<f32> {
        moment(s, self.fps, &self.marks, self.duration)
    }
    pub fn frame_count(&self) -> u32 {
        // Compare at the same precision as the frame clock. A duration of
        // exactly N frames must never round up to N+1 during multiplication.
        let fps = self.fps as f32;
        let n = (self.duration * fps).round() as u32;
        (n + u32::from((n as f32) / fps < self.duration)).max(1)
    }
    pub fn summary(&self) -> Value {
        let mut result = json!({
            "name":self.name,"size":[self.size.0,self.size.1],"fps":self.fps,"duration":self.duration,
            "frames":self.frame_count(),"marks":self.marks,"visuals":self.layers.len(),"sounds":self.sounds.len(),
            "warnings":self.warnings,
        });
        if let Some(p) = &self.plate {
            result["plate"] =
                json!({"id":p.id,"path":p.path,"frames":p.frames,"first":p.first,"fps":p.fps});
        }
        result
    }
}

fn parse_cue(row: &Row, start: f32, duration: f32, seed: u64, fps: u32) -> Result<Cue> {
    let mut map = serde_json::Map::<String, Value>::new();
    for (k, v) in &row.args {
        match k.as_str() {
            "at" | "dur" | "seed" | "mute" | "force" | "gain_db" | "pan" | "width" => continue,
            "id" | "kind" | "start" | "duration" | "gain_db_curve" | "pan_curve"
            | "width_curve" => {
                return Err(format!("reserved parameter '{k}'"));
            }
            "path" => map.insert(k.to_owned(), json!(v)),
            "reverse" => map.insert(k.to_owned(), json!(boolean(v)?)),
            "fade_in" | "fade_out" | "trim_start" | "trim_end" | "decay" => {
                map.insert(k.to_owned(), json!(seconds(v, fps)?))
            }
            _ => map.insert(k.to_owned(), json!(number(v)?)),
        };
    }
    let mut c: Cue = serde_json::from_value(Value::Object(map)).map_err(|e| e.to_string())?;
    c.id = row.id.clone();
    c.kind = row.sound.clone().ok_or("sfx needs a sound kind")?;
    c.duration = duration;
    c.start = start;
    c.seed = seed;
    for (key, base, slot, lo, hi) in [
        ("gain_db", &mut c.gain_db, &mut c.gain_db_curve, -96., 24.),
        ("pan", &mut c.pan, &mut c.pan_curve, -1., 1.),
        ("width", &mut c.width, &mut c.width_curve, 0., 2.),
    ] {
        if let Some(raw) = row.value(key) {
            let hint = |e: String| format!("{e}. See fx spec sfx.{key}");
            if !raw.contains(['~', ',', ':']) {
                *base = number(raw).map_err(hint)?;
                continue;
            }
            let curve =
                strike_sound::Curve::from(Track::from(row, key, *base, lo, hi).map_err(hint)?);
            *base = curve.keys[0].1;
            // A constant curve is equivalent to its scalar in renders and diffs.
            if curve.keys.iter().any(|&(_, v)| v != *base) {
                *slot = Some(curve);
            }
        }
    }
    strike_sound::validate(&c)?;
    // Link force to timbre and mass, without making louder cues the only way to add weight.
    if row.value("force").is_some() {
        let force = row.val("force", 1., 0., 4.)?;
        c.pitch = (c.pitch - 3.5 * (force - 1.)).clamp(-36., 36.);
        c.bass_db = (c.bass_db + 2.0 * (force - 1.)).clamp(-18., 18.);
        c.drive = (c.drive + 0.12 * (force - 1.)).clamp(0., 1.);
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn compile(text: &str) -> Result<Scene> {
        Scene::compile(&Document::parse(text)?, Path::new("."))
    }
    #[test]
    fn references_and_units() {
        let s=compile("scene A fps=50\nmark hit after-12f\nmark after 600ms\nlet mass 2\nsfx clang metal at=hit force=$mass\nslash arc at=hit-60ms width=~0:1,.25:2,1:0").unwrap();
        assert!((s.sounds[0].start - 0.36).abs() < 1e-6);
        assert_eq!(s.sounds[0].pitch, -3.5);
        assert!((s.layers[0].start - 0.3).abs() < 1e-6);
        assert_eq!(s.layers[0].width.at(0.25), 2.);
    }
    #[test]
    fn reject_bad_data() {
        for source in [
            "mark a b\nmark b a",
            "wave v intensty=3",
            "sound v",
            "flash a\nwave a",
            "flash a power=NaN",
            "sfx t impact pan=1.2",
            "ring r mask=late\nring late",
            "let a hello\norb o radius=$b",
            "mark b hit\nmark hit b",
        ] {
            assert!(compile(&format!("scene A\n{source}")).is_err(), "{source}");
        }
    }
    #[test]
    fn reversible() {
        let d = Document::parse(
            "# note\nscene \"Storm 7\"\nmark hit 10f\n  bolt b at=hit color=#fff // zap\n",
        )
        .unwrap();
        let p = d
            .patch(&["b.color=#90f".into(), "hit.at=50ms".into()])
            .unwrap();
        assert!(p.text().ends_with("  bolt b at=hit color=#90f // zap\n"));
        assert_eq!(compile(&p.text()).unwrap().layers[0].start, 0.05);
        assert!(d.text().contains("mark hit 10f"));
    }
    #[test]
    fn frame_counts_match_the_render_clock() {
        let mut s = compile("scene precision").unwrap();
        for fps in 1..=240 {
            s.fps = fps;
            for frames in [1, 7, 19, 99, fps * 60 - 1, fps * 60] {
                s.duration = frames as f32 / fps as f32;
                assert_eq!(s.frame_count(), frames, "{frames}f at {fps}");
                s.duration = s.duration.next_up();
                assert_eq!(s.frame_count(), frames + 1);
            }
        }
        assert!(seconds("0f", 0).is_err());
    }
    #[test]
    fn end_offsets_and_frame_units_share_the_scene_rate() {
        let scene=compile("scene timing fps=24 dur=1s\nmark early late-3f\nmark late end-18f\nfield flare expr=1 at=early dur=5f fade_in=2f fade_out=1f\nsfx tap crack at=late-3f fade_in=2f").unwrap();
        assert_eq!(scene.marks["early"], 3. / 24.);
        assert_eq!(scene.time("end-21f").unwrap(), scene.layers[0].start);
        assert_eq!(scene.layers[0].fade_in, 2. / 24.);
        assert_eq!(scene.layers[0].fade_out, 1. / 24.);
        assert_eq!(scene.layers[0].fade_in, scene.sounds[0].fade_in);
        assert_eq!(scene.layers[0].start, scene.sounds[0].start);
        assert_eq!(scene.marks.len(), 2);
        assert!(compile("scene timing\nmark end 1s").is_err());
        assert!(compile("scene fps=24 dur=1s").is_err());
        assert_eq!(compile("scene 'demo=1' fps=24").unwrap().name, "demo=1");
        let pulse = compile("scene A fps=24\nflash pulse at=4f dur=1f").unwrap();
        assert_eq!(pulse.layers[0].end(), pulse.time("5f").unwrap());
    }
    #[test]
    fn patch_only_touches_selected_tokens() {
        let source = "\u{feff}scene   'A shot'  fps=50\r\nmark hit at=150ms\r\n\tbolt  b  width=.04   at=hit color=#f00  // hi\r\nsfx k crack";
        let doc = Document::parse(source).unwrap();
        assert_eq!(doc.text(), source);
        let updated = doc
            .patch(&[
                "b.width=.1".into(),
                "b.color=~".into(),
                "b.power=3".into(),
                "hit.at=4f".into(),
                "k.kind=metal".into(),
            ])
            .unwrap();
        assert_eq!(
            updated.text(),
            "\u{feff}scene   'A shot'  fps=50\r\nmark hit at=4f\r\n\tbolt  b  width=.1   at=hit power=3  // hi\r\nsfx k metal"
        );
        assert!(
            doc.patch(&["b.width=.08".into(), "hit.at=missing".into()])
                .is_err()
        );
        assert!(
            doc.patch(&["b.width=.08".into(), "b.width=.09".into()])
                .is_err()
        );
        assert!(doc.patch(&["b.wdth=.1".into()]).is_err());
        assert!(doc.patch(&["b.kind=field".into()]).is_err());
        assert_eq!(doc.text(), source);
    }
    #[test]
    fn batch_replacement_and_quoted_arguments() {
        let d = Document::parse("scene test\nfield a expr='sin(x) + 1' // hi").unwrap();
        let path = "name 'a' // 2 \" ó \\ .png";
        let d = d
            .patch(&[
                "a.kind=sprite".into(),
                "a.expr=~".into(),
                format!("a.path={path}"),
            ])
            .unwrap();
        assert!(d.text().ends_with("// hi"));
        assert_eq!(d.rows[1].value("path"), Some(path));
        let row = &d.rows[1];
        let t = split(&row.format_line()).unwrap();
        assert_eq!(t[2], format!("path={path}"));
    }
    #[test]
    fn validate_every_kind_and_reject_missing_inputs() {
        for &(name, _, _) in VISUALS {
            let args = match name {
                "field" => "expr=1",
                "sprite" => "path=sample.png",
                "mesh" => "path=sample.glb",
                _ => "",
            };
            assert_eq!(
                compile(&format!("scene test\n{name} shape {args}"))
                    .unwrap()
                    .layers[0]
                    .kind
                    .name(),
                name
            );
        }
        for s in [
            "field f",
            "sprite s",
            "sprite s path=' '",
            "mesh shape",
            "mesh shape path=model.fbx",
            "mesh shape path=model.obj blend=add",
            "mesh shape path=model.obj rim=-1",
            "mark late at=",
            "let v value=",
            "let a $b\nlet b $a",
            "point actor 1,1,1",
            "sfx h sample",
            "flash f color=##fff",
            "wave r width=0:1,0:2",
            "ring q power=inf",
            "flash t fade_in=-3f",
        ] {
            assert!(compile(&format!("scene test\n{s}")).is_err(), "{s}");
        }
        let scene =
            compile("scene variables\nlet a $b\nlet b 2\nwave w radius=$a\nsfx k crack force=0")
                .unwrap();
        assert_eq!(scene.layers[0].radius.at(0.), 2.);
        assert!(scene.sounds.is_empty());
    }
    #[test]
    fn limits_apply_before_rendering() {
        assert!(size("3001x3000").is_err());
        assert!(compile("scene test\nfire f grid=257").is_err());
        assert!(compile("scene test\nsparks s count=20001").is_err());
        let mut src = String::from("scene test dur=10");
        for i in 0..12 {
            src.push_str(&format!("\nfire flame{i} grid=256 dur=1"));
        }
        assert!(compile(&format!("{src}\nfire extra grid=256 at=1")).is_ok());
        assert!(compile(&format!("{src}\nfire extra grid=256 at=.5")).is_err());
        assert!(Document::parse(&" ".repeat(1_048_577)).is_err());
    }
}
