//! Describe changes to the compiled shot. This catches indirect edits through
//! points, marks and shared variables as well as direct parameter overrides.
use super::number;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use strikeframe::scene::{Kind, Layer, Scene};

fn layer(l: &Layer) -> Value {
    // Compare the full compiled curves and field programs, not just their
    // evaluations at a few selected times. The internal forms stay local.
    let mut v = json!({
        "kind":l.kind.name(),"at":l.start,"dur":l.duration,"seed":l.seed,
        "pos":l.pos.to_array(),"to":l.to.to_array(),"direction":l.direction.to_array(),
        "color":l.tint.to_array(),"accent":l.accent.to_array(),"blend":format!("{:?}",l.blend),
        "plane":format!("{:?}",l.plane),"grid":l.grid,"expr":format!("{:?}",l.program),"bounds":l.bounds,
        "path":l.path,"count":l.count,"bend":l.bend,"sway":l.sway,"sweep":l.sweep,
        "speed":l.speed,"gravity":l.gravity,"drag":l.drag,"bounce":l.bounce,
        "spread":l.spread,"jitter":l.jitter,"warp":l.warp,"wind":l.wind,
        "turbulence":l.turbulence,"spill":l.spill,"force":l.force,
        "fade_in":l.fade_in,"fade_out":l.fade_out,"mask":l.mask,"mute":!l.visible,"bias":l.bias,
    });
    // An unaccented field inherits the base tint. Changing just color should
    // report one edit, even when the inherited tint changes with it.
    if l.kind == Kind::Field && l.accent == l.tint {
        v["accent"] = Value::Null;
    }
    for (key, curve) in [
        ("radius", &l.radius),
        ("width", &l.width),
        ("power", &l.power),
        ("opacity", &l.opacity),
        ("angle", &l.angle),
        ("pitch", &l.pitch),
        ("roll", &l.roll),
        ("rim", &l.rim),
        ("x", &l.offset[0]),
        ("y", &l.offset[1]),
        ("z", &l.offset[2]),
        ("dissolve", &l.dissolve),
    ] {
        v[key] = Value::String(format!("{curve:?}"));
    }
    v
}

fn entries(s: &Scene) -> BTreeMap<&str, Value> {
    let mut rows = BTreeMap::new();
    rows.insert(
        "scene",
        json!({"name":s.name,"dur":s.duration,"fps":s.fps,"seed":s.seed,
        "size":s.size,"bg":format!("{:?}",s.bg),"bloom":s.bloom}),
    );
    for (name, at) in &s.marks {
        rows.insert(name.as_str(), json!({"at":at,"kind":"mark"}));
    }
    if let Some(p) = &s.plate {
        rows.insert(
            &p.id,
            json!({"kind":"plate","path":p.path,"frames":p.frames,
            "first":p.first,"fps":p.fps,"x":format!("{:?}",p.x),
            "y":format!("{:?}",p.y),"scale":format!("{:?}",p.scale)}),
        );
    }
    for l in &s.layers {
        rows.insert(&l.id, layer(l));
    }
    for c in &s.sounds {
        let mut sound = json!(c);
        let map = sound.as_object_mut().unwrap();
        map.remove("id");
        // Present changes under the original scene property, including edits
        // to interior keys, shared variables and the interpolation mode.
        for name in ["pan", "gain_db", "width"] {
            if let Some(curve) = map.remove(&format!("{name}_curve")) {
                map.insert(name.into(), curve);
            }
        }
        let start = map.remove("start").unwrap();
        let duration = map.remove("duration").unwrap();
        sound["at"] = start;
        sound["dur"] = duration;
        rows.insert(&c.id, sound);
    }
    rows
}

#[derive(Default)]
pub struct Edits {
    pub fields: BTreeMap<String, Vec<String>>,
    pub timing_ms: BTreeMap<String, f64>,
    pub focus: Vec<f32>,
}

pub fn between(a: &Scene, b: &Scene) -> Edits {
    let (before, after) = (entries(a), entries(b));
    let mut edits = Edits::default();
    let ids: BTreeSet<_> = before.keys().chain(after.keys()).copied().collect();
    for id in ids {
        let fields = match (before.get(id), after.get(id)) {
            (Some(x), Some(y)) => {
                let keys: BTreeSet<_> = x
                    .as_object()
                    .unwrap()
                    .keys()
                    .chain(y.as_object().unwrap().keys())
                    .collect();
                for name in ["at", "dur"] {
                    if let (Some(u), Some(v)) = (x[name].as_f64(), y[name].as_f64())
                        && u != v
                    {
                        edits
                            .timing_ms
                            .insert(format!("{id}.{name}"), number(((v - u) * 1000.) as f32));
                    }
                }
                keys.into_iter()
                    .filter(|k| x[*k] != y[*k])
                    .cloned()
                    .collect()
            }
            (None, Some(_)) => vec!["added".into()],
            (Some(_), None) => vec!["removed".into()],
            _ => unreachable!(),
        };
        if !fields.is_empty() {
            edits.fields.insert(id.to_owned(), fields);
        }
    }
    let left: Vec<_> = a
        .layers
        .iter()
        .map(|l| &l.id)
        .filter(|id| after.contains_key(id.as_str()))
        .collect();
    let right: Vec<_> = b
        .layers
        .iter()
        .map(|l| &l.id)
        .filter(|id| before.contains_key(id.as_str()))
        .collect();
    if left != right {
        edits
            .fields
            .entry("scene".to_owned())
            .or_default()
            .push("order".into());
    }
    for s in [a, b] {
        for l in &s.layers {
            if edits.fields.contains_key(&l.id) && l.visible {
                let t = if l.peak() < s.duration {
                    l.peak()
                } else {
                    (l.start + s.duration) * 0.5
                };
                if !edits.focus.contains(&t) {
                    edits.focus.push(t);
                }
            }
        }
    }
    edits
}
