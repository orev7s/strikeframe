//! Short answers for individual settings. Keep user-visible spellings here,
//! e.g. "at" and "dur" rather than mixer implementation fields.
use serde_json::{Value, json};
use std::path::Path;
use strikeframe::scene::{COMMON, Document, Kind, Layer, Result, Scene};

const SCENE: &[(&str, &str)] = &[
    ("name", "Required title. Quote spaces in the scene line."),
    (
        "dur",
        "Shot length 10ms..60s, default 2s. Use s, ms or f at scene fps.",
    ),
    (
        "fps",
        "Integer frames/s 1..240, default 60. Frame-based times change with fps.",
    ),
    (
        "size",
        "WIDTHxHEIGHT pixels, default 900x600. 16..4096 per axis, up to 9 MP.",
    ),
    (
        "bg",
        "stage (default) | blocky | transparent | black | #RGB | #RRGGBB | plate (automatic with a plate row).",
    ),
    (
        "seed",
        "Unsigned 64-bit integer, default 1. Affects layers and cues without their own seed.",
    ),
    ("bloom", "Glow intensity 0..3, default .65."),
];

const PLATE: &[(&str, &str)] = &[
    (
        "path",
        "Required scene-relative still PNG or directory of numbered PNGs. See fx spec plate.",
    ),
    (
        "frames",
        "Integer 1..4096 for a sequence. Omit for a still.",
    ),
    (
        "first",
        "First frame number, default 0. first+frames must be at most 100000.",
    ),
    (
        "fps",
        "Integer frames/s 1..240 for a sequence, default scene fps. Holds the last frame.",
    ),
    (
        "x",
        "Horizontal center as a fraction of output width, -2..3, default .5. Accepts curves.",
    ),
    (
        "y",
        "Vertical center as a fraction of output height, -2..3, default .5. Accepts curves.",
    ),
    (
        "scale",
        "VFX scale .05..8, default 1. Accepts curves over the shot.",
    ),
];

const SOUND: &[(&str, &str)] = &[
    (
        "at",
        "Start at 0 (default), a time or a mark with one offset. See fx spec mark.",
    ),
    (
        "dur",
        "Dry length before speed, 1/48000s..120s, default 600ms. Echo and reverb can extend the tail.",
    ),
    (
        "seed",
        "Unsigned 64-bit integer. Derived from scene seed and cue ID by default.",
    ),
    ("mute", "true disables the cue, false by default."),
    (
        "force",
        "Weight 0..4, default 1. Zero mutes. Higher values lower pitch and raise bass and drive.",
    ),
    (
        "speed",
        "Playback rate .125..8, default 1. Affects duration. WAV pitch also affects speed.",
    ),
    (
        "pitch",
        "Pitch shift -36..36 semitones, default 0. On WAVs +12 doubles playback speed.",
    ),
    (
        "reverse",
        "true plays the dry source backward. Default false. Mix curves still run forward.",
    ),
    (
        "pan",
        "Equal-power pan from -1 left to 1 right, default 0 center. Try pan=~-.85,.7 across dry playback. See fx spec curves.",
    ),
    (
        "width",
        "Stereo spread 0..2, default 1. Try width=1.5,.2. Zero folds to mono before panning. Hard pans remove the side signal. See fx spec curves.",
    ),
    (
        "gain_db",
        "Output level after cue effects, -96..24 dB, default 0. Try gain_db=~0:-9,.6:-3,1:-12. Keys interpolate in dB. Use mute=true for silence. See fx spec curves.",
    ),
    (
        "fade_in",
        "Fade-in duration in playback time, 0..600s, default 0. Try 5ms.",
    ),
    (
        "fade_out",
        "Fade-out duration in playback time, 0..600s, default 0. Try 40ms.",
    ),
    (
        "highpass_hz",
        "High-pass cutoff 10..22000 Hz, default off. Must be below lowpass_hz.",
    ),
    (
        "lowpass_hz",
        "Low-pass cutoff 10..22000 Hz, default off. Must be above highpass_hz.",
    ),
    ("bass_db", "Bass gain -18..18 dB, default 0."),
    (
        "mid_db",
        "Midrange gain -18..18 dB, default 0. Set center with mid_hz.",
    ),
    (
        "mid_hz",
        "Midrange center 40..16000 Hz, default 1200. Use with mid_db.",
    ),
    ("treble_db", "Treble gain -18..18 dB, default 0."),
    ("drive", "Saturation 0..1, default 0."),
    (
        "threshold_db",
        "Compressor threshold -72..0 dB, default -18. Use ratio above 1.",
    ),
    ("ratio", "Compression ratio 1..20, default 1 (off)."),
    (
        "echo",
        "Echo mix 0..1, default 0. Set spacing with echo_ms.",
    ),
    (
        "echo_ms",
        "Delay 5..2000 milliseconds, default 180. Use a bare number with echo above 0.",
    ),
    ("feedback", "Echo feedback 0..0.9, default .32."),
    (
        "reverb",
        "Reverb mix 0..1, default 0. Check tails with fx check FILE --audio.",
    ),
    (
        "decay",
        "Reverb decay .1s..8s, default 1.4s. Use with reverb above 0.",
    ),
    (
        "path",
        "Required scene-relative WAV for sample only. See fx spec sample.",
    ),
    (
        "trim_start",
        "Sample only. Source start time, default 0. Try 120ms.",
    ),
    (
        "trim_end",
        "Sample only. Exclusive source end time after trim_start. Defaults to EOF, still limited by dur.",
    ),
];

fn controls(kind: &str) -> &'static [(&'static str, &'static str)] {
    match kind {
        "scene" => SCENE,
        "plate" => PLATE,
        "sfx" => SOUND,
        "mark" => &[(
            "at",
            "Required time. Use s, ms, f or one offset from another mark or end.",
        )],
        "let" => &[(
            "value",
            "Required whole value. Its type depends on each use of $ID.",
        )],
        "point" => &[(
            "pos",
            "Required x,y,z world coordinates -128..128 or an earlier point. Y points up.",
        )],
        _ => &[],
    }
}

pub(super) fn is_kind(kind: &str) -> bool {
    !controls(kind).is_empty()
        || strike_sound::KINDS.contains(&kind)
        || strikeframe::scene::VISUALS.iter().any(|v| v.0 == kind)
}

/// Names come from the same inventories as validation and leaf lookup. A bare
/// fire is the visual, while sfx.fire explicitly chooses the sound.
pub(super) fn names(path: &str) -> Option<String> {
    if path == "visual" {
        return Some(COMMON.to_owned());
    }
    if let Ok(kind) = Kind::parse(path) {
        return Some(
            kind.options()
                .split_whitespace()
                .chain(COMMON.split_whitespace())
                .filter(|key| kind.unused_option(key).is_none())
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    let sound = path.strip_prefix("sfx.").unwrap_or(path);
    let is_sound = strike_sound::KINDS.contains(&sound);
    let kind = if is_sound || path == "sound" {
        "sfx"
    } else {
        path
    };
    let options = controls(kind);
    (!options.is_empty()).then(|| {
        options
            .iter()
            .map(|(key, _)| *key)
            .filter(|key| !is_sound || sound == "sample" || !sample_only(key))
            .collect::<Vec<_>>()
            .join(" ")
    })
}

fn sample_only(key: &str) -> bool {
    matches!(key, "path" | "trim_start" | "trim_end")
}

// Identifiers are ASCII. Only suggest a unique repair, including transpositions.
fn near(a: &str, b: &str) -> bool {
    let (a, b) = if a.len() <= b.len() {
        (a.as_bytes(), b.as_bytes())
    } else {
        (b.as_bytes(), a.as_bytes())
    };
    if b.len() - a.len() > 1 {
        return false;
    }
    let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    if a.len() < b.len() {
        return a[i..] == b[i + 1..];
    }
    i < a.len()
        && (a[i + 1..] == b[i + 1..]
            || (i + 1 < a.len()
                && a[i] == b[i + 1]
                && a[i + 1] == b[i]
                && a[i + 2..] == b[i + 2..]))
}

fn repair(kind: &str, key: &str) -> Option<&'static str> {
    if kind == "sfx" && key == "gain" {
        return Some("gain_db");
    }
    let mut matches = controls(kind)
        .iter()
        .map(|pair| pair.0)
        .chain(Kind::parse(kind).into_iter().flat_map(|k| {
            COMMON
                .split_whitespace()
                .chain(k.options().split_whitespace())
                .filter(move |name| k.unused_option(name).is_none())
        }))
        .filter(|name| near(key, name));
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn unknown(kind: &str, key: &str) -> String {
    if let Some(name) = repair(kind, key) {
        format!("unknown option '{key}' for {kind}. Try '{name}'. See fx spec {kind}.{name}")
    } else {
        format!("unknown option '{key}' for {kind}. See fx spec {kind}")
    }
}

pub(in crate::cli) fn diagnostic(error: &str) -> Option<Value> {
    // Serde's full field list includes reserved internal mixer keys.
    if let Some((prefix, rest)) = error.rsplit_once("unknown field `")
        && let Some((key, _)) = rest.split_once("`, expected one of `id`, `kind`, `start`")
    {
        return Some(json!({"error":format!("{prefix}{}", unknown("sfx", key))}));
    }
    let (prefix, rest) = error.rsplit_once("unknown option '")?;
    let (key, rest) = rest.split_once("' for ")?;
    let kind = rest.split('.').next()?;
    if repair(kind, key).is_some() {
        return Some(json!({"error":format!("{prefix}{}", unknown(kind, key))}));
    }
    None
}

pub(in crate::cli) fn lookup(query: &str) -> Result<String> {
    let (mut kind, key) = query
        .rsplit_once('.')
        .ok_or("use KIND.KEY, e.g. slash.width")?;
    let sound = kind.strip_prefix("sfx.").or_else(|| {
        (Kind::parse(kind).is_err() && strike_sound::KINDS.contains(&kind)).then_some(kind)
    });
    if let Some(name) = sound {
        if !strike_sound::KINDS.contains(&name) {
            return Err(format!("unknown sound '{name}'. See fx spec sfx"));
        }
        if name != "sample" && sample_only(key) {
            return Err(format!("{query} is for sample only. See fx spec sample"));
        }
        kind = "sfx";
    }
    let options = controls(kind);
    if !options.is_empty() {
        return options
            .iter()
            .find(|pair| pair.0 == key)
            .map(|pair| pair.1.to_owned())
            .ok_or_else(|| unknown(kind, key));
    }
    let visual = Kind::parse(kind).map_err(|_| {
        format!("unknown kind '{kind}'. Use fx list or try fx spec slash.width,sfx.pan")
    })?;
    if let Some(reason) = visual.unused_option(key) {
        return Err(format!("{query} is unsupported. {reason}"));
    }
    if !visual
        .options()
        .split_whitespace()
        .chain(COMMON.split_whitespace())
        .any(|s| s == key)
    {
        return Err(unknown(kind, key));
    }
    if kind == "light"
        && let Some(text) = super::light::detail(key)
    {
        return Ok(text);
    }
    visual_key(kind, key)
}

// Read kind-dependent defaults from the same parser as the renderer. Compilation
// doesn't open assets. Supply only the parameters required to construct a layer.
pub(super) fn defaults(kind: &str) -> Result<Layer> {
    let required = match kind {
        "field" => "expr=1",
        "mesh" => "path=model.obj",
        "sprite" => "path=sprite.png",
        _ => "",
    };
    let doc = Document::parse(&format!("scene Defaults\n{kind} item {required}"))?;
    Scene::compile(&doc, Path::new("."))?
        .layers
        .pop()
        .ok_or_else(|| format!("no defaults for {kind}"))
}

fn visual_key(kind: &str, key: &str) -> Result<String> {
    let text = match key {
        "at" => "Start at 0 (default), a time or a mark with one offset. See fx spec mark.",
        "dur" => "Length 0.00002s..120s. Layer ends just before at+dur.",
        "pos" | "from" => {
            "Point name or x,y,z in world units. Use pos or from once. See fx spec point."
        }
        "to" => "Endpoint, default target. Start and end must differ. See fx spec point.",
        "x" | "y" | "z" => {
            "World offset -256..256 from pos or both endpoints, default 0. Accepts curves."
        }
        "color" if kind == "warp" => "Warp refracts earlier layers. It has no tint.",
        "color" => "Primary tint, #RGB or #RRGGBB.",
        "accent" if kind == "field" => {
            "Second tint, defaults to color. Scalar 0..1 blends color toward accent. Above 1 amplifies accent."
        }
        "accent" => "Secondary tint, #RGB or #RRGGBB. Sprite uses it on dissolve edges.",
        "seed" => "Unsigned 64-bit integer. Derived from scene seed and layer ID by default.",
        "power" if kind == "mesh" => {
            "Base shading 0..64, default 1. Accepts curves. At zero, visible surfaces still receive studio lighting."
        }
        "power" => "Brightness or distortion 0..64, default 1. Accepts curves.",
        "opacity" => "Opacity 0..1, default 1. Fades multiply it. Accepts curves.",
        "radius" => "Extent or scale 0..64, in world units for radial shapes. Accepts curves.",
        "angle" | "pitch" | "roll" => {
            "Rotation -36000..36000 degrees, default 0. Accepts curves. Mesh rotates roll Z, pitch X, then angle Y."
        }
        "blend" if kind == "mesh" => "Only over is supported.",
        "blend" => "add | over | screen | multiply.",
        "spill" => "Local light strength 0..32 on the stage and meshes.",
        "force" => {
            "0..4, default 1. Zero disables the layer. Its square root scales radius and power."
        }
        "fade_in" | "fade_out" => "Duration 0..3600s, default 0. Try 80ms or 4f.",
        "mask" => {
            "Coverage of an earlier ID or stage surface. Prefix ! to invert. Default none. See fx spec mask."
        }
        "mute" => "true disables the layer, false by default.",
        "bias" => "Depth offset -32..32 world units. Positive values pull forward.",
        "width" => "Stroke, particle or rim width 0..12 world units. Accepts curves.",
        "bend" if kind == "vortex" => "Vertical span -40..40 world units.",
        "bend" | "sway" => {
            "Arc height (bend) or lateral deflection (sway) -40..40, scaled by radius."
        }
        "sweep" => return Ok(sweep(kind)),
        "count" if matches!(kind, "sparks" | "shards" | "dust" | "vortex" | "mesh") => {
            "Integer 0..20000 particles. Up to 100000 counts per shot."
        }
        "count" if matches!(kind, "flash" | "rays") => "Integer 0..1024 rays.",
        "count" => "Integer 0..96 for secondary details.",
        "jitter" => "Irregularity 0..4.",
        "speed" if kind == "bolt" => "Restrike rate 0..240. Use sweep for travel.",
        "speed" if kind == "beam" => "Twist rate 0..240. Use sweep for travel.",
        "speed" if matches!(kind, "vortex" | "seal" | "orb" | "portal") => "Motion rate 0..240.",
        "speed" => "Launch speed 0..240 world units/s.",
        "gravity" => "Downward acceleration -100..100 world units/s².",
        "drag" => "Velocity damping 0..48 per second, default 1.8.",
        "bounce" => "Floor restitution 0..1, default .38.",
        "spread" => "Cone half-angle 0..180 degrees.",
        "direction" => "Nonzero x,y,z launch axis, normalized. Default 0,1,0.",
        "plane" if matches!(kind, "wave" | "seal") => {
            "ground (default, +X,+Z) | face (camera) | vertical (+X,+Y)."
        }
        "plane" => {
            "face (default, camera) | ground (+X,+Z) | vertical (+X,+Y). pos=foot alone keeps face."
        }
        "warp" => "Radial displacement -2..2, default .12. Zero disables refraction.",
        "wind" => "Horizontal flow -1..1, default 0.",
        "turbulence" => "Swirl 0..3, default 1.",
        "grid" => "Fluid cells per side, integer 32..256, default 128. Try 64 for previews.",
        "expr" => "Required scalar over x,y,t. See fx spec math for functions.",
        "bounds" => {
            "xmin,ymin,xmax,ymax in -1..1, min < max. Default -1,-1,1,1. Clips without rescaling."
        }
        "path" if kind == "mesh" => {
            "Required scene-relative GLB (static or rigid animation) or geometry OBJ, 32 MiB. GLB supports opaque base color PNGs embedded on TEXCOORD_0, up to 4096 per axis and 16777216 pixels total. Nearest or linear filtering, no mipmaps. Check with fx asset-info PATH. Try examples/mesh/tidefan.glb."
        }
        "path" => "Required scene-relative still PNG. Up to 8192 px/axis and 16777216 pixels.",
        "dissolve" => "0 intact (default) to 1 dissolved. Accepts curves.",
        "clip" => {
            "First GLB clip plays by default. Use a zero-based index (clip=0), a unique exact name or clip=off for the rest pose. Digits and off take priority over names. See fx asset-info PATH for clips and seconds. Try examples/mesh/sunwing.glb."
        }
        "rate" => {
            "GLB clip speed .125..8, default 1. Time in clip seconds = (scene time - at) * rate. Last pose holds until layer ends. For contact at 0.8s use at=hit-800ms or rate=2 at=hit-400ms."
        }
        "rim" => "Mesh grazing emission 0..64, default 0. Accepts curves.",
        _ => return Err(format!("see fx spec {kind},visual for {key}")),
    };
    let default = match key {
        "dur" => format!("{}s", defaults(kind)?.duration),
        "pos" | "from" => match kind {
            "slash" | "bolt" | "trail" | "beam" => "actor",
            "wave" | "seal" | "cracks" | "fire" | "smoke" => "foot",
            "mesh" => "center",
            _ => "target",
        }
        .to_owned(),
        "blend" if kind != "mesh" => format!("{:?}", defaults(kind)?.blend).to_lowercase(),
        "bias" if kind == "field" => ".62 for face, .025 otherwise".to_owned(),
        "bias" => defaults(kind)?.bias.to_string(),
        "width" => defaults(kind)?.width.at(0.).to_string(),
        "radius" => defaults(kind)?.radius.at(0.).to_string(),
        "count" => defaults(kind)?.count.to_string(),
        "gravity" => defaults(kind)?.gravity.to_string(),
        "speed" => defaults(kind)?.speed.to_string(),
        "spread" => defaults(kind)?.spread.to_degrees().round().to_string(),
        "spill" => defaults(kind)?.spill.to_string(),
        "bend" => defaults(kind)?.bend.to_string(),
        "sway" => defaults(kind)?.sway.to_string(),
        "jitter" => defaults(kind)?.jitter.to_string(),
        _ => return Ok(text.to_owned()),
    };
    Ok(format!("{text} Default {default}."))
}

pub(super) fn sweep(kind: &str) -> String {
    let (default, at) = match kind {
        "beam" => (".11", "300ms at=hit-33ms. speed controls twist"),
        "bolt" => (".06", "300ms at=hit-18ms. speed controls restrikes"),
        _ => (".42", "400ms at=hit-168ms"),
    };
    format!(
        "sweep=.01..1 (default {default}). Tip arrives at at+dur*sweep. Use <1 for visible contact. Try dur={at}."
    )
}
