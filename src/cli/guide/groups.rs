//! A small index of related controls. Every group has a space-delimited name
//! list for -k. Prose stays local to that group and never expands other topics.
use super::{commands, keys, light};
use serde_json::{Value, json};
use strikeframe::scene::{Result, VISUALS};

// Prefixes, group, names, compact answer. Prefixes sharing a group are listed
// together in the index. Kind-dependent defaults are read below.
const SPRAYS: &str = "sparks|shards|dust";
const CAMERA: &str = "render|frame|inspect|compare|sheet|sequence|atlas|layers";
const GROUPS: &[(&str, &str, &str, &str)] = &[
    (
        "light",
        "aim",
        "pos from x y z to aim_x aim_y aim_z",
        "Spot, area and sun. pos (or from) defaults to 2,4,2. to defaults to target. Offset source with x y z and target with aim_x aim_y aim_z. All six take -256..256 curves, default 0. Keep endpoints distinct.",
    ),
    (
        "light",
        "shadows",
        "shadow softness size angle",
        "Studio lights. shadow=0 (0..1, zero skips casting). softness=1 (0..4, zero for hard edges) scales source size or sun angle. All take curves. Use fewer shadowed lights or a shorter local range for previews.",
    ),
    (
        "light",
        "surface",
        "color kelvin power spill diffuse specular",
        "Studio lights add to stage and mesh surfaces. color=#fff times kelvin=6500 (1800..12000 K), power=1 (0..64), spill=1 (0..32), diffuse=1 specular=1 (0..4). All except color and spill take curves. Add a halo for visible glow.",
    ),
    (
        "mesh",
        "motion",
        "clip rate pos x y z radius angle pitch roll",
        "GLB clip=0 if present, name or off. rate=1 (.125..8), last pose holds. From pos=center, animate x y z (-256..256), radius (0..64, default 1) and roll Z, pitch X, angle Y (degrees, -36000..36000). Offsets and rotations default to 0.",
    ),
    (
        "mesh",
        "material",
        "color accent power rim opacity blend mask",
        "color tints the surface, accent the rim. Animate power=1 and rim=0 (0..64), opacity=1 (0..1). power=0 keeps studio lighting. blend=over only. Stage masks only. Later effects can use this mesh ID as a mask.",
    ),
    (
        "mesh",
        "particles",
        "count speed gravity width",
        "Surface sparks. count=0 (0..20000), speed=3 (0..240), gravity=2 (-100..100), width=.022 (0..12, curves).",
    ),
    (
        SPRAYS,
        "motion",
        "direction spread speed gravity drag bounce",
        "direction=0,1,0 (nonzero axis), spread=114 (0..180° half-angle), speed 0..240 units/s, gravity -100..100 units/s², drag=1.8 (0..48/s), bounce=.38 (0..1).",
    ),
    (
        SPRAYS,
        "appearance",
        "count width radius color accent power opacity blend",
        "count 0..20000. Animate width 0..12, radius=1 (0..64, launch spread), power=1 (0..64), opacity=1 (0..1). color and accent take hex.",
    ),
    (
        "slash|trail|beam|bolt",
        "motion",
        "from pos to x y z angle sweep",
        "from=actor (or pos) to=target. Move both ends with x y z curves. Rotate in degrees with angle. Contact at at+dur*sweep.",
    ),
    (
        "fire|smoke|ink",
        "motion",
        "wind turbulence grid angle",
        "wind=0 (-1..1), turbulence=1 (0..3), grid=128 (32..256 per side). Try grid=64 for previews. Rotate the flow with angle in degrees.",
    ),
    (
        "visual",
        "timing",
        "at dur fade_in fade_out mute",
        "at=0 or a mark with one offset. dur depends on kind. fade_in=0 fade_out=0 in s, ms or f. mute=false. See fx spec mark.at.",
    ),
    (
        "visual",
        "appearance",
        "color accent power opacity blend mask spill",
        "Hex color and accent where supported. power=1 (0..64) and opacity=1 (0..1) take curves. blend=add|over|screen|multiply, mask=earlierID or stage surface, spill=0..32. See KIND.KEY for restrictions.",
    ),
    (
        "sfx",
        "source",
        "at dur seed mute force reverse speed pitch",
        "at=0 dur=600ms, seed from scene and ID. mute=false reverse=false. force=1 (0..4) adjusts timbre, zero mutes. speed=1 (.125..8), pitch=0 (-36..36 semitones, also changes WAV speed).",
    ),
    (
        "sfx",
        "mix",
        "gain_db pan width fade_in fade_out",
        "gain_db=0 (-96..24), pan=0 (-1 left..1 right), width=1 (0 mono..2 wide). Curves follow dry playback and hold through tails. fade_in=0 fade_out=0 in playback time (0..600s).",
    ),
    (
        "sfx",
        "eq",
        "highpass_hz lowpass_hz bass_db mid_db mid_hz treble_db",
        "highpass_hz < lowpass_hz (10..22000 Hz, both off by default). bass_db=0 mid_db=0 treble_db=0 (-18..18 dB). mid_hz=1200 (40..16000 Hz).",
    ),
    (
        "sfx",
        "dynamics",
        "drive threshold_db ratio",
        "drive=0 (0..1 saturation). Compressor threshold_db=-18 (-72..0 dB), ratio=1 (1..20, 1 disables compression).",
    ),
    (
        "sfx",
        "space",
        "echo echo_ms feedback reverb decay",
        "echo=0 reverb=0 (0..1 mix). echo_ms=180 (5..2000 ms), feedback=.32 (0..0.9), decay=1.4s (.1..8s). Check tails with fx check FILE --audio.",
    ),
    (
        "sfx",
        "trim",
        "path trim_start trim_end dur",
        "sample only. path to a WAV, trim_start=0. Stop at the earliest of absolute trim_end (exclusive), EOF and trim_start + dur (default 600ms).",
    ),
    (
        "time",
        "units",
        "s ms f",
        "Seconds by default. At 60 fps, 0.5 = .5s = 500ms = 30f. Times in f follow scene.fps.",
    ),
    (
        "time",
        "mark",
        "at",
        "mark hit 500ms then at=hit, at=hit-2f or at=end-80ms. Use one offset. Start in [0,scene.dur). Move linked cues with -s hit.at=600ms.",
    ),
    (
        "curves",
        "visual",
        "power opacity radius angle x y z width dissolve pitch roll rim",
        "Where supported. Linear over dur, ~ smoothstep. Use up to 128 evenly spaced values or increasing time:value keys in 0..1. Endpoints hold. Try power=~0:0,.4:2,1:0.",
    ),
    (
        "curves",
        "light",
        "power opacity x y z radius angle aim_x aim_y aim_z range falloff size cone feather kelvin diffuse specular shadow softness",
        "power opacity x y z for all. Legacy radius. Studio kelvin diffuse specular shadow softness. Aimed aim_x aim_y aim_z. Local range falloff size. Spot cone feather. Sun angle. Linear over dur, ~ smoothstep.",
    ),
    (
        "curves",
        "plate",
        "x y scale",
        "Across the full shot. Fractional x=.5 y=.5 (-2..3), scale=1 (.05..8). Try x=~.2,.8. Clear exports omit placement.",
    ),
    (
        "curves",
        "sfx",
        "gain_db pan width",
        "gain_db pan width follow dry playback after trim, speed and WAV pitch. Reverse keeps curves forward. Last value holds through tails. Try pan=~-.8,.8.",
    ),
    (
        CAMERA,
        "sampling",
        "--samples --shutter",
        "--samples 1..16 (default 1) averages centered subframes. More samples smooth motion and cost more renders. --shutter 0..1 frame (default .55). One sample or zero shutter seeks exactly.",
    ),
    (
        "session",
        "edit",
        "show set check",
        "show ID or show ID.KEY,ID.KEY. Apply set ID.KEY=VALUE ... atomically, ~ restores a default. check -s ID.KEY=VALUE is temporary.",
    ),
    (
        "session",
        "history",
        "status checkpoint rollback undo redo",
        "status lists history. checkpoint NAME saves a version. rollback NAME restores it. undo or redo one step. New set or rollback clears redo. Up to 32 steps and 32 checkpoints.",
    ),
    (
        "session",
        "save",
        "write quit --journal --resume",
        "write -o FILE.fx saves a copy. Only transient sessions allow write --in-place and drop unsaved edits at quit or EOF. fx session FILE --journal DIR keeps history. Reopen with fx session --resume DIR.",
    ),
    (
        "run|batch",
        "review",
        "status approve stop resume",
        "Use --manual to stop at every gate. Check status DIR and review preview. approve DIR PASS accepts the current gate. stop DIR requests a pause. Wait for paused before resume DIR. Resume never approves. Prefix each with fx or fx batch.",
    ),
    (
        "run|batch",
        "plan",
        "set check frame sheet inspect compare audio render sequence atlas layers",
        "One command per line after pass NAME. Omit input files. set persists edits. -s is temporary. Use compare -s without --all-frames. Use direct commands for check --show. See fx help run or fx batch run --help.",
    ),
];

pub(super) fn index() -> Value {
    let mut answer = json!({
        "use":"fx spec KIND.GROUP or -k for names. Try fx spec commands,render.flags,batch.run.jobs",
        "light": light::TYPES
    });
    for (kinds, group, _, _) in GROUPS {
        let list = answer[*kinds].as_str().unwrap_or("");
        answer[*kinds] = json!(format!("{list} {group}").trim());
    }
    answer
}

pub(super) fn query(path: &str, names: bool) -> Option<Result<Value>> {
    if names && matches!(path, "time" | "curves") {
        return Some(Ok(index()[path].take()));
    }
    let (kind, name) = path.split_once('.')?;
    if kind == "light" {
        let (ty, key) = name
            .split_once('.')
            .map_or((name, None), |(a, b)| (a, Some(b)));
        if light::is_type(ty) {
            return Some(light::typed(ty, key, names));
        }
    }
    let (group, leaf) = name
        .split_once('.')
        .map_or((name, None), |(g, k)| (g, Some(k)));
    let (kinds, _, fields, info) = GROUPS.iter().find(|(kinds, candidate, _, _)| {
        *candidate == group && kinds.split('|').any(|prefix| kind == prefix)
    })?;
    if let Some(leaf) = leaf {
        let parent = if kind == "curves" { group } else { kind };
        if *kinds != CAMERA && !keys::is_kind(parent) {
            return None;
        }
        if !fields
            .split_whitespace()
            .any(|k| k.trim_start_matches("--") == leaf)
        {
            return Some(Err(format!(
                "unknown key '{leaf}' in {kind}.{group}. See fx spec -k {kind}.{group}"
            )));
        }
        let direct = format!("{parent}.{leaf}");
        if *kinds == CAMERA {
            return commands::query(&direct, names);
        }
        return Some(keys::lookup(&direct).map(|text| {
            if names {
                json!(leaf)
            } else {
                Value::String(text)
            }
        }));
    }
    if names {
        return Some(Ok(json!(fields)));
    }
    if *kinds == SPRAYS {
        return Some(keys::defaults(kind).map(|l| {
            let defaults = if name == "motion" {
                format!("speed={} gravity={}", l.speed, l.gravity)
            } else {
                format!(
                    "count={} width={} blend={}",
                    l.count,
                    l.width.at(0.),
                    format!("{:?}", l.blend).to_lowercase()
                )
            };
            json!(format!("{info} Defaults {defaults}."))
        }));
    }
    Some(Ok(json!(info)))
}

// Factor the exact intersection within each family. Only whole kinds and
// command flag lists participate, never focused groups or individual leaves.
pub(super) fn share(topics: &mut Value) {
    let mut families = std::collections::BTreeMap::<_, Vec<_>>::new();
    for (path, value) in topics.as_object_mut().unwrap() {
        let Value::String(names) = value else {
            continue;
        };
        let family = if VISUALS.iter().any(|v| v.0 == path)
            || path.strip_prefix("light.").is_some_and(light::is_type)
        {
            "visual"
        } else if matches!(path.as_str(), "sfx" | "sound")
            || strike_sound::KINDS.contains(&path.strip_prefix("sfx.").unwrap_or(path))
        {
            "sfx"
        } else if names.starts_with("--") && commands::is_list(path) {
            "flags"
        } else {
            continue;
        };
        families.entry(family).or_default().push(names);
    }
    let mut shared = serde_json::Map::new();
    for (family, lists) in families {
        if lists.len() < 2 {
            continue;
        }
        if lists[1..].iter().all(|s| **s == *lists[0]) {
            shared.insert(family.into(), Value::String(lists[0].clone()));
            for list in lists {
                list.clear();
            }
            continue;
        }
        let first = lists[0].clone();
        let mut common = first.split_whitespace().collect::<Vec<_>>();
        for list in &lists[1..] {
            common.retain(|key| list.split_whitespace().any(|k| k == *key));
        }
        if common.is_empty() {
            continue;
        }
        for list in lists {
            *list = list
                .split_whitespace()
                .filter(|key| !common.contains(key))
                .collect::<Vec<_>>()
                .join(" ");
        }
        shared.insert(family.into(), Value::String(common.join(" ")));
    }
    if !shared.is_empty() {
        topics["common"] = Value::Object(shared);
    }
}
