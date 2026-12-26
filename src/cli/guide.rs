//! In-binary reference, with option names sourced from the scene compiler.
mod commands;
mod groups;
mod keys;
mod light;
pub(super) use keys::{diagnostic, lookup};
use serde_json::{Value, json};
use strikeframe::scene::{COMMON, Kind, Result, VISUALS};

const PRESETS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/presets.rs"));

pub(super) fn preset(name: &str) -> Result<&'static str> {
    PRESETS
        .iter()
        .find(|p| p.0 == name)
        .map(|p| p.1)
        .ok_or_else(|| format!("unknown preset '{name}'. Run fx list for choices"))
}

pub(super) fn list() -> Value {
    json!({"presets":PRESETS.iter().map(|p|p.0).collect::<Vec<_>>(),
        "visuals":VISUALS.iter().map(|v|v.0).collect::<Vec<_>>(),"sounds":strike_sound::KINDS,
        "next":["fx new PRESET -o shot.fx","fx spec KIND"]})
}

pub(super) fn spec(args: &[String], names: bool) -> Result<Value> {
    if names && args.is_empty() {
        return Ok(groups::index());
    }
    if args.is_empty() {
        return Ok(json!({
            "format":"UTF-8 .fx, one statement per line. Quote spaces. Use // for comments. IDs are unique.",
            "example":["scene \"First cut\" dur=1.5s fps=60","mark hit 500ms","slash blade at=hit-168ms dur=400ms color=#ff163c","flash spark at=hit","sfx knock impact at=hit gain_db=-5"],
            "time":"Seconds, s, ms, f, hit+2f or end-1f. Link image and sound to one mark.",
            "topics":"scene mark point let visual curves mask field math flow mesh plate sfx sample samples",
            "learn":"fx list for kinds. fx spec groups for topics. fx spec -k mesh.motion,sfx.eq for keys. fx spec slash.width,render.samples for details."
        }));
    }
    if args.len() > 1 || args[0].contains(',') {
        let mut topics = json!({});
        let mut errors = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for name in args.iter().flat_map(|arg| arg.split(',')).map(str::trim) {
            if !seen.insert(name) {
                continue;
            }
            match topic(name, names) {
                Ok(answer) => topics[name] = answer,
                Err(message) => errors.push(message),
            }
        }
        if names {
            groups::share(&mut topics);
        }
        if let Some(first) = errors.first() {
            // One structured diagnostic for the session stream or CLI stderr.
            let mut reply = json!({"error":first,"partial":topics});
            if errors.len() > 1 {
                reply["errors"] = json!(errors);
            }
            return Ok(reply);
        }
        return Ok(topics);
    }
    let k = args[0].trim();
    let answer = topic(k, names)?;
    Ok(if answer.is_string() {
        json!({k:answer})
    } else {
        answer
    })
}

fn topic(k: &str, names: bool) -> Result<Value> {
    if k == "groups" {
        return Ok(groups::index());
    }
    if let Some(answer) = groups::query(k, names) {
        return answer;
    }
    if names && let Some(answer) = keys::names(k) {
        return Ok(Value::String(answer));
    }
    // Language lookups are the hot path. They don't need a command tree.
    let root = k.split('.').next().unwrap_or(k);
    if !keys::is_kind(root)
        && let Some(command) = commands::query(k, names)
    {
        return command;
    }
    let detail = reference(k)?;
    if names {
        let names = match &detail {
            Value::Object(fields) => fields.keys().cloned().collect::<Vec<_>>().join(" "),
            _ => k.rsplit('.').next().unwrap_or(k).to_owned(),
        };
        return Ok(Value::String(names));
    }
    Ok(detail)
}

fn reference(k: &str) -> Result<Value> {
    match k {
        "" => Err("empty spec topic. Try fx spec slash.width,bolt.sweep".into()),
        "scene" => Ok(json!({
            "syntax":"scene \"Name\" dur=2s fps=60 size=900x600 bg=stage seed=1 bloom=.65",
            "limits":{"dur":"10ms..60s","fps":"1..240","size":"16..4096 per axis, up to 9 MP","seed":"unsigned 64-bit","bloom":"0..3"},
            "format":"First row. Options shown are defaults. 1 MiB, 256 rows. IDs match [A-Za-z_][A-Za-z0-9_]{0,63}.",
            "bg":"stage | blocky | transparent | black | #RGB | #RRGGBB | plate (requires a plate row)",
            "edit":"fx patch shot.fx scene.fps=30 scene.dur=2s -o retimed.fx",
            "next":"fx spec visual,sfx"
        })),
        "mark" | "time" => Ok(json!({
            "syntax":"mark ID TIME","example":["mark hit 500ms","mark release hit+2f","flash star at=hit","sfx pop crack at=release"],
            "units":"Seconds, s, ms or f at scene fps. at accepts one offset from a mark or end. Use 0 <= at < scene.dur. Moving a mark retimes every linked cue.",
            "preview":"fx frame shot.fx -a hit-1f -o lead.png","edit":"-s hit.at=600ms"
        })),
        "point" => Ok(json!({
            "syntax":"point ID X,Y,Z","units":"World coordinates -128..128. Y points up. A capsule is 2 units tall.",
            "anchors":Value::from_iter(strikeframe::scene::anchors().into_iter().map(|(k,v)| (k,json!(v.to_array())))),
            "pixels":"fx project target actor -1,1,0 --size 900x600",
            "example":["point sky 0,5,-1","bolt arc from=sky to=target"],"edit":"-s sky.pos=1,6,0"
        })),
        "let" => Ok(json!({
            "syntax":"let ID VALUE","use":"$ID replaces a whole value in a statement",
            "example":["let weight 1.4","sparks embers force=$weight","sfx thud impact force=$weight"],"edit":"-s weight.value=1.1"
        })),
        "curves" | "curve" => Ok(json!({
            "parameters":"power opacity radius angle x y z width dissolve pitch roll rim (when supported). See fx spec curves.light,curves.plate.",
            "time":"0..1 across layer duration. Up to 128 equally spaced values or increasing time:value keys. Linear by default. Prefix ~ for smoothstep per segment. Endpoints hold.",
            "sfx":"pan gain_db width follow dry playback after trims, speed and WAV pitch. Reverse flips sound only. Echo and reverb tails hold the last value.",
            "sound_example":"sfx arc charge dur=800ms pan=~-.8,.7 gain_db=-3,-6 width=1.4,.1",
            "example":"orb pulse dur=1s radius=~0:.05,.62:1.3,1:0 opacity=0,1,1,0 y=0,1.2"
        })),
        "visual" => Ok(json!({
            "syntax":"KIND ID at=TIME dur=LENGTH key=value ...","common":COMMON,
            "position":"pos or from takes a point or x,y,z. x y z offset both endpoints except independent light.aim. World units, Y up. angle in degrees. Positive bias pulls forward for occlusion.",
            "color":"#RGB or #RRGGBB. power 0..64, opacity 0..1, spill 0..32, force 0..4.",
            "mix":"blend=add|over|screen|multiply. Mesh geometry first, other effects in source order.",
            "timing":"at defaults to 0. fade_in and fade_out take durations. mute=true disables the layer.",
            "next":"fx spec point,mask,curves or one key like fx spec slash.width"
        })),
        "mask" | "masks" => Ok(json!({
            "syntax":"mask=earlierID|actor|target|cast|floor. Prefix ! to invert. Up to 16 distinct masks.",
            "coverage":"An inactive layer gives zero coverage. Stage masks work on transparent exports too. Mesh accepts only stage masks. Later effects can use the visible mesh surface as a mask.",
            "example":["field disc pos=center expr=\"smoothstep(.8,.75,r)\" color=#248","field stripes pos=center mask=disc expr=\"step(.5,fract(6*y+t))\" color=#fc4"]
        })),
        "samples" | "sampling" => Ok(json!({
            "review":"sheet, inspect and compare auto-pick up to six times. -a replaces them with 1..64 times, in order. 28f..32f includes both ends. end is the duration, beyond the last export frame.",
            "export":"Frame i seeks i/fps seconds from i=0 while i/fps < dur. --samples 1..16 averages centered subframes. --shutter 0..1 sets exposure in frame units (.55 default). One sample or zero shutter seeks exactly.",
            "compare":"--all-frames checks every export time at matched fps and duration. rgba_equal compares all bytes. changed_frames uses premultiplied RGB and alpha.",
            "wav":"fx spec sample for WAV input"
        })),
        "math" | "expressions" | "expression" => Ok(json!({
            "domain":"x,y in -1..1, t in 0..1 across the layer, r=length(x,y), a=atan2(y,x) radians, seed, pi, tau. Nonfinite results become zero.",
            "syntax":"One scalar. Decimal or 1e-3, parentheses, + - * / % ^. Power binds before unary minus and associates right. % keeps dividend sign.",
            "unary":"sin cos tan asin acos atan abs sign floor ceil round sqrt exp exp2 log log2 fract saturate",
            "binary":"atan2(y,x) pow(x,n) min(x,y) max(x,y) mod(x,y) length(x,y) step(edge,x)",
            "range":"fract(x)=x-floor(x). mod uses floor division. saturate clamps to 0..1. clamp(x,lo,hi), mix(a,b,u), smoothstep(lo,hi,x). Swap edges for a falling ramp.",
            "texture":"noise(x,y) and five-octave fbm(x,y) return 0..1. circle(x,y,radius) and box(x,y,halfWidth,halfHeight) give signed distance, negative inside.",
            "limits":"4096 bytes, 512 terms, depth 48, 252 compiled instructions.",
            "example":"field petals pos=center radius=1.4 expr=\"exp(-54*abs(r-.54-.21*cos(6*a+4*t)))*sin(pi*t)\" color=#6fc"
        })),
        "flow" => Ok(json!({
            "anchors":"Fire and smoke rise from pos (default foot). Ink spreads around pos (default target). Camera-facing. Negative bias can cut a plume against the floor.",
            "controls":"grid=32..256 per side (128 default). wind=-1..1, turbulence=0..3. Use color to tint. angle rotates the flow. radius sets half its canvas width.",
            "preview":"Try grid=64 in a session. Up to 786432 active grid cells.",
            "example":"fire plume pos=foot dur=1.2s radius=2 grid=96 wind=.2 turbulence=1"
        })),
        "plate" => Ok(json!({
            "example":"plate back path=\"clean.png\" x=.5 y=.5 scale=1",
            "sequence":"plate back path=\"frames\" frames=60 first=0 fps=30",
            "try":"fx frame shot.fx -a 0 -o clean.png",
            "source":"One scene-relative still PNG or directory of %05d.png frames. Omit bg or set bg=plate. First defaults to 0, fps to scene fps. Holds last frame. Add WAV via sfx sample.",
            "placement":"x,y position the VFX center in output fractions (-2..3). scale=.05..8. Curves span scene duration. --transparent and atlas omit plate and placement.",
            "limits":"4096 px/axis, 9 MP, 64 MiB per PNG. Up to 4096 frames and 4 GiB total. first+frames <= 100000."
        })),
        "sfx" | "sound" => Ok(json!({
            "syntax":"sfx ID KIND at=0 dur=600ms key=value ...","kinds":strike_sound::KINDS,"detail":"fx spec sfx.fire or fx spec sfx.eq,sfx.space,sfx.dynamics",
            "source":"seed, force=0..4 (0 mutes, 1 neutral, higher adds weight), mute, reverse, speed=.125..8, pitch=-36..36 semitones, fade_in and fade_out in playback time",
            "mix":"gain_db=-96..24, pan=-1 left to 1 right, width=0 mono to 2 wide (1 original). All three take curves over dry playback. See fx spec curves or fx spec sfx.pan.",
            "eq":"highpass_hz lowpass_hz (10..22000), mid_hz (40..16000), bass_db mid_db treble_db (-18..18)",
            "dynamics":"drive=0..1 threshold_db=-72..0 ratio=1..20",
            "space":"echo=0..1 echo_ms=5..2000 feedback=0..0.9 reverb=0..1 decay=.1s..8s",
            "example":"sfx slide wind pan=~-.8,.8 gain_db=-12,-3,-9 width=1,.2",
            "try":"fx new airlock -o door.fx && fx audio door.fx -o mix.wav --stems layers"
        })),
        _ if VISUALS.iter().any(|v| v.0 == k) => Ok(visual(k)),
        _ if strike_sound::KINDS.contains(&k) => Ok(sound(k)),
        _ if k
            .strip_prefix("sfx.")
            .is_some_and(|name| strike_sound::KINDS.contains(&name)) =>
        {
            Ok(sound(&k[4..]))
        }
        _ if k.contains('.') => keys::lookup(k).map(Value::String),
        _ => Err(format!(
            "unknown topic '{k}'. Use fx list for kinds, fx spec for topics or fx help COMMAND"
        )),
    }
}

fn visual(k: &str) -> Value {
    let (_, desc, keys) = VISUALS.iter().find(|v| v.0 == k).unwrap();
    let sample = match k {
        "slash" | "trail" => "from=actor to=target dur=400ms sweep=.42 bend=1.8 width=.4",
        "beam" => "from=actor to=target dur=300ms sweep=.11 color=#63bfff",
        "bolt" => "from=actor to=target dur=300ms sweep=.06 color=#63bfff",
        "cracks" => "pos=foot radius=2.6 count=9",
        "sparks" | "shards" | "dust" => "pos=target count=48 speed=7 direction=-1,1,0 spread=80",
        "vortex" => "pos=center radius=1.4 count=120 speed=2",
        "flash" => "pos=target dur=110ms radius=1.1 count=6",
        "halo" => "pos=target dur=460ms radius=2 power=0,1,0 color=#f35",
        "light" => "type=spot pos=2,4,2 to=target cone=50 feather=.25 power=2",
        "rays" => "count=48 spread=135 angle=30 radius=3",
        "wave" | "seal" | "ring" => "plane=ground pos=foot radius=2.4 width=.04",
        "orb" | "portal" => "pos=center radius=~.1,1.2,.1 speed=2",
        "warp" => "pos=target radius=2 warp=.16",
        "fire" | "smoke" => "pos=foot dur=1.2s grid=96 wind=.2 turbulence=1",
        "ink" => "pos=target dur=1.2s grid=96 wind=.2 turbulence=1",
        "field" => "pos=center expr=\"exp(-50*abs(r-.8*t))\" color=#39f accent=#aff",
        "sprite" => "path=\"sigil.png\" dissolve=0,1",
        "mesh" => {
            "path=shard.obj pos=center radius=1 angle=0,180 pitch=15 rim=2 accent=#6ff count=120 speed=3"
        }
        _ => "pos=center",
    };
    let kind = Kind::parse(k).unwrap();
    let common = COMMON
        .split_whitespace()
        .filter(|key| kind.unused_option(key).is_none())
        .collect::<Vec<_>>()
        .join(" ");
    let mut item = json!({"kind":k,"effect":desc,"keys":keys,"common":common,
        "example":format!("{k} fx1 {sample}"),"next":format!("fx spec {k}.KEY or fx spec visual")});
    let note = match k {
        "light" => {
            item["next"] =
                json!("fx spec light.spot,light.aim,light.shadows or fx spec -k light.area");
            "Choose type=point|spot|area|sun to illuminate surfaces. Omit type for a fading legacy flash. radius and bias are legacy only. angle is sun only."
        }
        "slash" | "trail" | "beam" | "bolt" => {
            item["note"] = json!(keys::sweep(k));
            ""
        }
        "sparks" | "shards" | "dust" => {
            "spread is a cone half-angle in degrees, speed is world units per second. count 0..20000, bounce 0..1."
        }
        "wave" | "seal" => {
            "Defaults to pos=foot plane=ground. Also face (camera) or vertical (world XY)."
        }
        "ring" => {
            "Defaults to pos=target plane=face (camera), even when moved to foot. Use plane=ground for a floor ring or vertical for world XY."
        }
        "fire" | "smoke" => {
            "Rises from pos (default foot). grid 32..256, wind -1..1, turbulence 0..3. See fx spec flow."
        }
        "ink" => {
            "Centered on pos (default target). grid 32..256, wind -1..1, turbulence 0..3. See fx spec flow."
        }
        "field" => {
            "fx spec math lists functions and variables. Scalar 0..1 controls coverage and blends color toward an optional accent. Above 1 amplifies it. plane=face (camera, default), ground (+X,+Z) or vertical (+X,+Y). bounds=xmin,ymin,xmax,ymax in -1..1, increasing. Clips without rescaling."
        }
        "sprite" => {
            "Still PNG relative to scene. radius is half the longest side. dissolve 0..1. Try fx frame shot.fx --transparent -o sigil.png"
        }
        "mesh" => {
            "Local GLB or geometry OBJ. GLB accepts opaque PNG base color on TEXCOORD_0 and rigid node animation. First clip plays from at, then holds. Use fx asset-info PATH for clip indices and names, clip=off for rest, rate=2 for double speed. radius fits rest bounds once. angle/pitch/roll animate Y/X/Z in degrees. rim 0..64, count 0..20000 surface sparks, both default 0. blend=over, stage masks only. Use mask=fx1 on a later effect. See fx help asset-info to create shard.obj."
        }
        "warp" => "Distorts earlier layers. Use warp=-2..2 for strength. No tint.",
        _ => "",
    };
    if !note.is_empty() {
        item["note"] = json!(note)
    }
    if k == "fire" {
        item["also"] = json!("fx spec sfx.fire for the sound")
    }
    item
}

fn sound(k: &str) -> Value {
    let desc = match k {
        "whoosh" => "Air displacement peaking near 60% of the cue",
        "impact" => "Close attack with a descending sub thud",
        "crack" => "Fast, dry snap",
        "metal" => "Inharmonic metallic ring",
        "debris" => "Scattered impacts and diminishing bounces",
        "rumble" => "Low turbulent vibration",
        "thunder" => "Initial report, reflections and rolling bass",
        "charge" => "Rising pulses peaking near the end",
        "zap" => "A short downward electrical sweep",
        "fire" => "Roar, hiss and scattered pops",
        "wind" => "Gusts and filtered broadband air",
        "glass" => "Brittle fracture and falling shards",
        "sample" => {
            "Scene-relative mono/stereo WAV up to 384 kHz (8/16/24/32-bit PCM or float32). From trim_start (default 0) to the earliest of absolute trim_end (exclusive), trim_start + dur (default 600ms), or EOF. Varispeed multiplies speed by 2^(pitch/12). Try fx audio shot.fx -o foley.wav"
        }
        _ => unreachable!(),
    };
    let args = if k == "sample" {
        " path=\"foley.wav\" trim_start=120ms trim_end=700ms pan=~-.5,.7"
    } else {
        ""
    };
    json!({"kind":k,"sound":desc,"example":format!("sfx cue {k}{args} dur=650ms gain_db=-6"),
        "next":"fx spec sfx for effects, pan, fades and filters"})
}
