//! Short answers for individual keys. The scene compiler owns applicability.
use serde_json::{Value, json};
use strikeframe::scene::{COMMON, Result, VISUALS};

pub(super) fn lookup(query: &str) -> Result<Value> {
    let (kind, key) = query.split_once('.').unwrap();
    let Some((_, _, keys)) = VISUALS.iter().find(|v| v.0 == kind) else {
        return Err(format!("unknown topic '{query}'. Use a visual KIND.KEY like slash.width or fx spec sfx for sound controls"));
    };
    if !keys.split_whitespace().chain(COMMON.split_whitespace()).any(|s| s == key) {
        return Err(format!("unknown option '{key}' for {kind}. See fx spec {kind},visual"));
    }
    let text = match key {
        "at" => "Start at 0 (default), a time or a mark with one offset. See fx spec mark.",
        "dur" => "Length 0.00002s..120s. Layer ends just before at+dur.",
        "pos" | "from" => "Point name or x,y,z in world units. Use pos or from once. See fx spec point.",
        "to" => "Endpoint, default target. Must differ from from. See fx spec point.",
        "x" | "y" | "z" => "World offset -256..256 from pos or both endpoints. Accepts curves.",
        "color" if kind == "warp" => "Warp refracts earlier layers. It has no tint.",
        "color" => "Primary tint, #RGB or #RRGGBB.",
        "accent" if kind == "field" => "Optional second tint. Scalar 0..1 blends color toward accent. Above 1 amplifies accent.",
        "accent" if matches!(kind, "light" | "fire" | "smoke" | "ink" | "warp") => "Unused here. Use color for a light or flow, warp for refraction.",
        "accent" => "Secondary tint, #RGB or #RRGGBB. Sprite uses it on dissolve edges.",
        "seed" => "Unsigned 64-bit integer. Defaults to a deterministic seed from the scene seed and ID.",
        "power" => "Brightness or distortion 0..64, default 1. Accepts curves.",
        "opacity" => "Opacity 0..1, default 1. Fades multiply it. Accepts curves.",
        "radius" => "Extent or scale 0..64, in world units for radial shapes. Accepts curves.",
        "angle" if matches!(kind, "ring" | "halo" | "light" | "warp") => "Unused on this radial effect. Use plane for ring orientation.",
        "angle" | "pitch" | "roll" => "Rotation -36000..36000 degrees. Accepts curves. Mesh rotates roll Z, pitch X, then angle Y.",
        "blend" if kind == "mesh" => "Only over is supported.",
        "blend" => "add | over | screen | multiply. See fx spec visual.",
        "spill" => "Local light strength 0..32 on the stage and meshes.",
        "force" => "0..4, default 1. Zero disables the layer. Its square root scales radius and power.",
        "fade_in" | "fade_out" => "Nonnegative duration, default 0. Try 80ms or 4f.",
        "mask" => "Coverage of an earlier ID or stage surface. Prefix ! to invert. See fx spec mask.",
        "mute" => "true disables the layer, false by default.",
        "bias" => "Depth offset -32..32 world units. Positive values let the layer cross nearer surfaces.",
        "width" => "Stroke, particle or rim width 0..12 world units. Accepts curves.",
        "bend" if kind == "vortex" => "Vertical span -40..40 world units.",
        "bend" | "sway" => "Arc height (bend) or lateral deflection (sway) -40..40, scaled by radius.",
        "sweep" => return Ok(json!(sweep(kind))),
        "count" if matches!(kind, "sparks" | "shards" | "dust" | "vortex" | "mesh") => "0..20000 particles. Up to 100000 counts per shot.",
        "count" if matches!(kind, "flash" | "rays") => "0..1024 rays.",
        "count" => "Integer 0..96 for secondary details.",
        "jitter" => "Irregularity 0..4. Default .15 on bolt, .06 otherwise.",
        "speed" if kind == "bolt" => "Restrike rate 0..240, default 20. Use sweep for travel.",
        "speed" if kind == "beam" => "Twist rate 0..240, default 1. Use sweep for travel.",
        "speed" if matches!(kind, "vortex" | "seal" | "orb" | "portal") => "Motion rate 0..240, default 1.",
        "speed" => "Launch speed 0..240 world units/s.",
        "gravity" => "Downward acceleration -100..100 world units/s².",
        "drag" => "Velocity damping 0..48 per second.",
        "bounce" => "Floor restitution 0..1.",
        "spread" => "Cone half-angle 0..180 degrees.",
        "direction" => "Nonzero x,y,z launch axis, normalized. Default 0,1,0.",
        "plane" if matches!(kind, "wave" | "seal") => "ground (default, +X,+Z) | face (camera) | vertical (+X,+Y).",
        "plane" => "face (default, camera) | ground (+X,+Z) | vertical (+X,+Y). pos=foot alone keeps face.",
        "warp" => "Radial displacement strength -2..2. Zero disables refraction.",
        "wind" => "Horizontal flow -1..1, default 0.",
        "turbulence" => "Swirl 0..3, default 1.",
        "grid" => "Fluid simulation cells per side 32..256, default 128. Try 64 for previews.",
        "expr" => "Required scalar over x,y,t. See fx spec math for functions.",
        "bounds" => "xmin,ymin,xmax,ymax in -1..1, min < max. Clips the field without rescaling.",
        "path" if kind == "mesh" => "Scene-relative static GLB or geometry OBJ. Check with fx asset-info PATH.",
        "path" => "Scene-relative still PNG. Up to 8192 px/axis and 16777216 pixels.",
        "dissolve" => "0 intact to 1 dissolved. Accepts curves.",
        "rim" => "Mesh grazing emission 0..64, default 0. Accepts curves.",
        _ => return Err(format!("see fx spec {kind},visual for {key}")),
    };
    Ok(json!(text))
}

pub(super) fn sweep(kind: &str) -> String {
    let (default, at) = match kind {
        "beam" => (".11", "300ms at=hit-33ms. speed controls twist"),
        "bolt" => (".06", "300ms at=hit-18ms. speed controls restrikes"),
        _ => (".42", "400ms at=hit-168ms"),
    };
    format!("sweep=.01..1 (default {default}). Tip arrives at at+dur*sweep. Use <1 for visible contact. Try dur={at}.")
}
