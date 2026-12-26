//! A light without a type keeps its original envelope, defaults and controls.
//! Keep range, default and type restrictions together for groups and leaf help.
use super::keys;
use serde_json::{Value, json};
use strikeframe::scene::{Kind, Result};

pub(super) const TYPES: &str = "point spot area sun legacy";
const LOCAL: &str = "point spot area";
const AIMED: &str = "spot area sun";
const STUDIO: &str = "point spot area sun";

struct Control {
    keys: &'static str,
    types: &'static str,
    limits: (f32, f32),
    default: f32,
    meaning: &'static str,
}

impl Control {
    fn default_for(&self, kind: &str) -> f32 {
        if self.keys == "size" && kind == "area" {
            1.
        } else {
            self.default
        }
    }

    fn describe(&self, kind: Option<&str>) -> String {
        let types = match kind.unwrap_or(self.types) {
            STUDIO => "Studio lights".into(),
            types => format!("type={} only", types.replace(' ', "|")),
        };
        let (lo, hi) = self.limits;
        let default = self.default_for(kind.unwrap_or(""));
        let extra = if self.keys == "size" && kind.is_none() {
            " (area 1)"
        } else {
            ""
        };
        format!(
            "{types}. {}. {lo}..{hi}, default {default}{extra}. Linear curve over dur, ~ smoothstep.",
            self.meaning
        )
    }
}

const CONTROLS: &[Control] = &[
    Control {
        keys: "aim_x aim_y aim_z",
        types: AIMED,
        limits: (-256., 256.),
        default: 0.,
        meaning: "World offset of to, independent of source motion",
    },
    Control {
        keys: "range",
        types: LOCAL,
        limits: (0., 64.),
        default: 8.,
        meaning: "Reach in world units. Zero turns the light off",
    },
    Control {
        keys: "falloff",
        types: LOCAL,
        limits: (0., 4.),
        default: 2.,
        meaning: "Distance exponent. Zero keeps the range cutoff",
    },
    Control {
        keys: "size",
        types: LOCAL,
        limits: (0., 16.),
        default: 0.12,
        meaning: "Source radius in world units. Broadens highlights and soft shadows",
    },
    Control {
        keys: "cone",
        types: "spot",
        limits: (1., 175.),
        default: 50.,
        meaning: "Full cone angle in degrees",
    },
    Control {
        keys: "feather",
        types: "spot",
        limits: (0., 1.),
        default: 0.25,
        meaning: "Fraction of cone angle fading to the rim. Zero gives a sharp edge",
    },
    Control {
        keys: "angle",
        types: "sun",
        limits: (0., 45.),
        default: 0.53,
        meaning: "Angular diameter in degrees. Zero gives hard shadows",
    },
    Control {
        keys: "kelvin",
        types: STUDIO,
        limits: (1800., 12000.),
        default: 6500.,
        meaning: "Color temperature in K, multiplied by color. 6500 is neutral",
    },
    Control {
        keys: "diffuse",
        types: STUDIO,
        limits: (0., 4.),
        default: 1.,
        meaning: "Diffuse response multiplier",
    },
    Control {
        keys: "specular",
        types: STUDIO,
        limits: (0., 4.),
        default: 1.,
        meaning: "Highlight multiplier",
    },
    Control {
        keys: "shadow",
        types: STUDIO,
        limits: (0., 1.),
        default: 0.,
        meaning: "Shadow strength on this light. Zero skips shadow work",
    },
    Control {
        keys: "softness",
        types: STUDIO,
        limits: (0., 4.),
        default: 1.,
        meaning: "Shadow spread multiplier for size or sun angle. Zero gives hard shadows",
    },
];

fn control(key: &str) -> Option<&'static Control> {
    CONTROLS
        .iter()
        .find(|c| c.keys.split_whitespace().any(|k| k == key))
}

fn supports(kind: &str, key: &str) -> bool {
    if let Some(c) = control(key) {
        return c.types.split_whitespace().any(|t| t == kind);
    }
    match key {
        "type" => kind != "legacy",
        "to" => kind != "legacy" && kind != "point",
        "bias" | "radius" => kind == "legacy",
        _ => true,
    }
}

pub(super) fn detail(key: &str) -> Option<String> {
    if let Some(c) = control(key) {
        return Some(c.describe(None));
    }
    Some(match key {
        "type" => "Fixed point|spot|area|sun. Default untyped legacy flash. Studio lights add to stage and mesh surfaces, up to 32 active per sample. See fx spec light.spot.",
        "pos" | "from" => "Fixed source point or x,y,z (-128..128). Use pos or from once. Default 2,4,2 for studio lights, target for legacy. Animate with x y z.",
        "x" | "y" | "z" => "Source offset -256..256 world units, default 0. Linear curve over dur, ~ smoothstep. Aimed lights move the target with aim_x aim_y aim_z.",
        "to" => "type=spot|area|sun only. Fixed point or x,y,z (-128..128), default target. Aim must stay distinct from the source. Animate with aim_x aim_y aim_z.",
        "color" => "Fixed #RGB or #RRGGBB. Studio default #fff multiplied by kelvin. Legacy default #ffc078.",
        "radius" => "Legacy only. Reach 0..64 world units, default 2.6. Linear curve over dur, ~ smoothstep. Studio lights use range and size or sun angle.",
        "bias" => "Legacy accepts -32..32 world units, default 0.025. Fixed. Light spill ignores depth bias.",
        "blend" => "Fixed add (default). Legacy accepts over, screen or multiply too, but spill always adds.",
        "seed" => "Fixed unsigned 64-bit integer, derived from scene seed and ID by default. Lights have no random variation.",
        "spill" => "Fixed intensity multiplier 0..32, default 1. Zero disables lighting. Animate power instead.",
        "force" => "Fixed 0..4, default 1. Square root scales power and legacy radius. Zero disables the light.",
        "power" => "Brightness 0..64, default 1. Linear curve over dur, ~ smoothstep. Legacy also fades automatically.",
        "opacity" => "Intensity multiplier 0..1, default 1, multiplied by fades. Linear curve over dur, ~ smoothstep.",
        _ => return None,
    }.to_owned())
}

pub(super) fn is_type(name: &str) -> bool {
    TYPES.split_whitespace().any(|kind| name == kind)
}

pub(super) fn typed(kind: &str, key: Option<&str>, names: bool) -> Result<Value> {
    if let Some(key) = key {
        if !supports(kind, key) {
            return Err(format!(
                "light.{kind} does not support {key}. See fx spec light.{key}"
            ));
        }
        let text = if let Some(c) = control(key) {
            c.describe(Some(kind))
        } else {
            keys::lookup(&format!("light.{key}"))?
        };
        return Ok(json!(if names { key } else { &text }));
    }
    if names {
        let all = keys::names(Kind::Light.name()).unwrap();
        return Ok(json!(
            all.split_whitespace()
                .filter(|k| supports(kind, k))
                .collect::<Vec<_>>()
                .join(" ")
        ));
    }
    let (info, fields) = match kind {
        "legacy" => {
            return Ok(json!({
                "example":"light hitlight pos=target radius=2.6 power=1",
                "note":"Omit type for the built-in flash and decay. radius, bias and non-add blends are legacy only. No aim or shadow controls."
            }));
        }
        "point" => ("Radiates in all directions, no aim.", "range falloff size"),
        "spot" => (
            "cone is the full angle in degrees. feather softens its edge.",
            "cone feather range falloff size",
        ),
        "area" => (
            "One-sided disk facing to. size is its radius in world units.",
            "size range falloff",
        ),
        "sun" => (
            "Distant parallel rays from pos toward to. angle is angular diameter in degrees. No local attenuation.",
            "angle",
        ),
        _ => unreachable!(),
    };
    let mut example = format!("light key type={kind} pos=2,4,2");
    if kind != "point" {
        example.push_str(" to=target");
    }
    let mut ranges = Vec::new();
    for key in fields.split_whitespace() {
        let c = control(key).unwrap();
        example.push_str(&format!(" {key}={}", c.default_for(kind)));
        ranges.push(format!("{key} {}..{}", c.limits.0, c.limits.1));
    }
    Ok(json!({"example":example,"note":info,"curves":ranges.join(", ")}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use strikeframe::scene::{Document, Layer, Scene, Track};

    fn parse(kind: &str, opts: &str) -> Result<Layer> {
        let ty = if kind == "legacy" {
            String::new()
        } else {
            format!("type={kind}")
        };
        let doc = Document::parse(&format!("scene Defaults\nlight lamp {ty} {opts}"))?;
        Scene::compile(&doc, Path::new(".")).map(|mut s| s.layers.remove(0))
    }

    fn track<'a>(layer: &'a Layer, key: &str) -> &'a Track {
        let l = layer.light.as_ref().unwrap();
        match key {
            "aim_x" => &l.aim[0],
            "aim_y" => &l.aim[1],
            "aim_z" => &l.aim[2],
            "angle" => &layer.angle,
            "range" => &l.range,
            "falloff" => &l.falloff,
            "size" => &l.size,
            "cone" => &l.cone,
            "feather" => &l.feather,
            "kelvin" => &l.kelvin,
            "diffuse" => &l.diffuse,
            "specular" => &l.specular,
            "shadow" => &l.shadow,
            "softness" => &l.softness,
            _ => panic!("unverified light track {key}"),
        }
    }

    #[test]
    fn advertised_tracks_match_the_parser_for_every_type() {
        for kind in TYPES.split_whitespace() {
            let default = parse(kind, "").unwrap();
            for c in CONTROLS {
                let (lo, hi) = c.limits;
                for key in c.keys.split_whitespace() {
                    let curve = parse(kind, &format!("{key}={lo},{hi}"));
                    assert_eq!(curve.is_ok(), supports(kind, key), "{kind}.{key}");
                    let Ok(curve) = curve else { continue };
                    assert_eq!(
                        track(&default, key).at(0.),
                        c.default_for(kind),
                        "{kind}.{key}"
                    );
                    assert_eq!(track(&curve, key).at(0.25), lo + (hi - lo) * 0.25);
                    let smooth = parse(kind, &format!("{key}=~{lo},{hi}")).unwrap();
                    assert_eq!(track(&smooth, key).at(0.25), lo + (hi - lo) * 0.15625);
                    for invalid in [lo.next_down(), hi.next_up()] {
                        assert!(
                            parse(kind, &format!("{key}={invalid}")).is_err(),
                            "{kind}.{key} accepts {invalid}"
                        );
                    }
                }
            }
        }
    }
}
