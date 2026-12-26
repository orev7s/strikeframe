//! Exercise a copied kit after its original media disappear, and the named
//! timeline through the same CLI used by an external editor.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use strikeframe::{
    render::{Engine, View},
    scene::{Document, Scene},
};
use tempfile::tempdir;

fn command(d: &Path, args: &[&str], ok: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_fx"))
        .args(args)
        .current_dir(d)
        .env("PATH", "")
        .env_remove("FX_FFMPEG")
        .env("RAYON_NUM_THREADS", "2")
        .output()
        .unwrap();
    assert_eq!(output.status.success(), ok, "{args:?}: {output:?}");
    let (reply, empty) = if ok {
        (output.stdout, output.stderr)
    } else {
        (output.stderr, output.stdout)
    };
    assert!(empty.is_empty());
    assert_eq!(reply.iter().filter(|&&c| c == b'\n').count(), 1);
    serde_json::from_slice(&reply).unwrap()
}

fn run(d: &Path, args: &[&str]) -> Value {
    command(d, args, true)
}
fn reject(d: &Path, inputs: &[&str], needle: &str) {
    let mut args = vec!["assemble", "-o", "bad"];
    args.extend(inputs);
    let msg = command(d, &args, false);
    assert!(msg["error"].as_str().unwrap().contains(needle), "{msg}");
    assert!(!d.join("bad").exists());
    assert!(
        !fs::read_dir(d).unwrap().any(|f| f
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".fx-"))
    );
}

fn scene(path: &Path) -> Scene {
    let doc = Document::parse(&fs::read_to_string(path).unwrap()).unwrap();
    Scene::compile(&doc, path.parent().unwrap()).unwrap()
}

fn samples(s: &Scene) -> (Vec<Vec<u8>>, Vec<[f32; 2]>) {
    let mut engine = Engine::new();
    let frames = (0..s.frame_count())
        .map(|n| {
            engine
                .frame(s, n as f32 / s.fps as f32, View::new(s))
                .unwrap()
        })
        .collect();
    (
        frames,
        strike_sound::mix(&s.sounds, s.duration, &s.base)
            .unwrap()
            .samples,
    )
}

#[test]
fn relocated_kit_matches_every_frame_and_sample() {
    let root = tempdir().unwrap();
    let d = root.path();
    let src = d.join("source @ home");
    let plates = src.join("plate = selected");
    fs::create_dir_all(&plates).unwrap();
    fs::create_dir(src.join("nested")).unwrap();
    for n in 1..=4 {
        strike_media::png(
            &plates.join(format!("{n:05}.png")),
            96,
            64,
            &[n * 17, 24, 36, 255].repeat(96 * 64),
        )
        .unwrap();
    }
    let stamp = src.join("tip.png");
    strike_media::png(&stamp, 6, 4, &[6, 244, 42, 194].repeat(24)).unwrap();
    strike_media::png(
        &src.join("nested/tip.png"),
        6,
        4,
        &[255, 70, 42, 151].repeat(24),
    )
    .unwrap();
    fs::write(src.join("tiny.obj"), "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    fs::write(
        src.join("model.glb"),
        include_bytes!("../examples/mesh/jewel.glb"),
    )
    .unwrap();
    let mut wav = hound::WavWriter::create(
        src.join("bell = one.wav"),
        hound::WavSpec {
            channels: 1,
            sample_rate: 24000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for i in 0..6000 {
        wav.write_sample(((i * 811) % 2201 - 1100) as i16).unwrap();
    }
    wav.finalize().unwrap();
    let source = format!(
        r#"# Private note
scene "take = two" size=96x64 fps=24 dur=9f
let unused "/old/private/input"
let asset "{}"
let alias $asset
let directory "plate = selected"
let n 2
plate back path=$directory frames=$n first=2 fps=12 x=~.47,0.52
mark hit 2f
sprite one path=$alias dur=9f angle=0,90
sprite two path=nested/tip.png dur=8f pos=actor
sprite same path=./tip.png at=hit dur=6f pos=foot
mesh tri path=tiny.obj at=hit dur=7f pos=target
mesh gem path=model.glb dur=8f angle=0,120
sfx bell sample path="bell = one.wav" at=hit trim_start=15ms trim_end=133ms reverse=true dur=5f
sfx muted sample path="bell = one.wav" mute=true
"#,
        stamp.display()
    );
    let input = src.join("@a=b.fx");
    fs::write(&input, &source).unwrap();
    let expected = samples(&scene(&input));
    assert!(expected.0[0] != expected.0[6] && expected.1.iter().any(|f| f[0] != 0.));
    let reply = run(d, &["assemble", "source @ home/@a=b.fx", "-o", "kit"]);
    assert_eq!(reply["assets"], 7);
    assert_eq!(reply["hits"], json!(["hit"]));
    assert_eq!(fs::read_to_string(&input).unwrap(), source);
    fs::rename(&src, d.join("hidden")).unwrap();
    fs::rename(d.join("kit"), d.join("moved")).unwrap();
    let moved = d.join("moved/scene.fx");
    let text = fs::read_to_string(&moved).unwrap();
    assert!(text.contains("let alias $asset") && text.contains("sprite one"));
    for forbidden in ["private", "Private", "source @ home", "bell =", "../"] {
        assert!(!text.contains(forbidden), "{text}");
    }
    let p = d.join("moved/assets/plate");
    assert_eq!(fs::read_dir(&p).unwrap().count(), 2);
    assert!(p.join("00002.png").exists() && p.join("00003.png").exists());
    run(d, &["check", "moved/scene.fx", "--audio"]);
    assert!(samples(&scene(&moved)) == expected);
    command(d, &["assemble", "moved/scene.fx", "-o", "moved"], false);
    assert_eq!(fs::read_to_string(&moved).unwrap(), text);
}

#[test]
fn references_stay_local_and_randomness_survives_renaming() {
    let root = tempdir().unwrap();
    let d = root.path();
    let text = r##"scene A seed=121 size=96x64 dur=1s fps=24
mark hit after-3f
mark after end-9f
mark before -3f
let anchor abc
point abc 0,1,1
point x $anchor
let markTime hit-1f
let mass .2
let clip !sin
let formula "sin(x * pi) + abs(y) + t * noise(x,y)"
field sin expr=$formula pos=x at=$markTime dur=6f color=abc
sparks burst at=hit direction=abc mask=$clip dur=.4 count=3
wave wave mask=!cast at=before+3f dur=.2
ring start radius=$mass mask=target dur=.2
sfx tap crack at=hit dur=5f pan=~0,0.4
"##;
    fs::write(d.join("@a=b.fx"), text).unwrap();
    let original = scene(&d.join("@a=b.fx"));
    run(d, &["assemble", "./@a=b.fx", "-o", "plain"]);
    run(d, &["assemble", "a=./@a=b.fx", "-o", "solo"]);
    let equal = run(
        d,
        &["compare", "plain/scene.fx", "solo/scene.fx", "--all-frames"],
    );
    assert_eq!(equal["rgba_equal"], true);
    assert_eq!(equal["audio_changed"], false);
    run(
        d,
        &["assemble", "a=./@a=b.fx", "b@12f=./@a=b.fx", "-o", "both"],
    );
    let path = d.join("both/scene.fx");
    let combined = scene(&path);
    assert_eq!(combined.duration, 1.5);
    assert_eq!(combined.marks["b_hit"], 1.);
    assert_eq!(combined.marks["a_hit"], 0.5);
    assert_eq!(combined.layers[4].seed, original.layers[0].seed);
    assert_eq!(combined.layers[4].tint, original.layers[0].tint);
    assert_eq!(combined.layers[5].mask.as_deref(), Some("!b_sin"));
    assert_eq!(combined.layers[6].mask.as_deref(), Some("!cast"));
    assert_eq!(combined.layers[7].start, 0.5);
    assert_eq!(combined.sounds[1].seed, original.sounds[0].seed);
    let stamped = fs::read_to_string(&path).unwrap();
    assert!(stamped.contains("let b_formula \"sin(x * pi) + abs(y) + t * noise(x,y)\""));
    assert!(stamped.contains("let b_anchor b_abc") && stamped.contains("let b_clip !b_sin"));
    run(
        d,
        &["patch", "both/scene.fx", "b.at=6f", "-o", "both/moved.fx"],
    );
    let moved = scene(&d.join("both/moved.fx"));
    assert_eq!(moved.marks["a_hit"], 0.5);
    assert_eq!(moved.layers[7].start, 0.25);
    assert_eq!(moved.sounds[1].start, 0.75);
    command(
        d,
        &["patch", "both/scene.fx", "b.at=99s", "--in-place"],
        false,
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), stamped);
}

#[test]
fn presets_share_a_view_and_keep_separate_hit_controls() {
    let root = tempdir().unwrap();
    let d = root.path();
    let reply = run(
        d,
        &["assemble", "cut=@strike", "ice@36f=@frost", "-o", "pair"],
    );
    assert_eq!(reply["view_from"], "cut");
    assert_eq!(reply["overrides"], json!({"ice":["bloom"]}));
    assert_eq!(reply["hits"], json!(["cut_hit", "ice_hit"]));
    let original = scene(&d.join("pair/scene.fx"));
    run(
        d,
        &[
            "patch",
            "pair/scene.fx",
            "cut_hit.at=cut+36f",
            "-o",
            "pair/new.fx",
        ],
    );
    let changed = scene(&d.join("pair/new.fx"));
    for (old, new) in original.layers.iter().zip(&changed.layers) {
        let delta = if old.id.starts_with("cut_") { 0.1 } else { 0. };
        assert!((new.start - old.start - delta).abs() < 1e-6, "{}", old.id);
    }
    assert_eq!(original.marks["ice_hit"], changed.marks["ice_hit"]);
    assert_eq!(
        changed
            .sounds
            .iter()
            .find(|c| c.id == "cut_knock")
            .unwrap()
            .start,
        changed.marks["cut_hit"]
    );
}

#[test]
fn limits_and_invalid_media_fail_before_publication() {
    let root = tempdir().unwrap();
    let d = root.path();
    fs::write(
        d.join("small.fx"),
        "scene tiny dur=1s\nmark hit .2\nflash star at=hit",
    )
    .unwrap();
    fs::write(d.join("slow.fx"), "scene slow fps=24").unwrap();
    fs::write(d.join("broken.png"), "a note").unwrap();
    fs::write(
        d.join("plate.fx"),
        "scene plate dur=1s\nplate back path=broken.png",
    )
    .unwrap();
    reject(d, &["a=small.fx", "b=slow.fx"], "fps");
    reject(d, &["a=small.fx", "a=@strike"], "duplicate");
    reject(d, &["a=small.fx", "a_hit=@strike"], "duplicate");
    reject(d, &["a=plate.fx", "b=plate.fx"], "plate");
    reject(d, &["a=plate.fx", "b=@strike"], "plate duration");
    reject(d, &["a@1f=plate.fx"], "plate");
    reject(d, &["a@-1f=small.fx"], "nonnegative");
    reject(d, &["a@59.1s=small.fx"], "60s");
    reject(d, &["a@1f=small.fx", "small.fx"], "name each");
    reject(d, &["a=@unknown"], "unknown preset");
    reject(d, &["bad-id=@strike"], "group");
    let boundary = run(d, &["assemble", "a@59s=small.fx", "-o", "limit"]);
    assert_eq!(boundary["duration"], 60.);
    for (kind, path) in [
        ("sprite one", "broken.png"),
        ("sfx cue sample mute=true", "x.wav"),
        ("mesh tri", "x.obj"),
    ] {
        fs::write(d.join(path), "invalid media").unwrap();
        fs::write(
            d.join("broken.fx"),
            format!("scene bad\n{kind} path={path}"),
        )
        .unwrap();
        reject(d, &["broken.fx"], path);
    }
    fs::write(
        d.join("broken.fx"),
        "scene bad\nsfx cue sample mute=true path=missing.wav",
    )
    .unwrap();
    reject(d, &["broken.fx"], "missing.wav");
    let inputs: Vec<_> = (0..33).map(|n| format!("g{n}=small.fx")).collect();
    let names: Vec<_> = inputs.iter().map(String::as_str).collect();
    reject(d, &names, "32 inputs");
    let mut args = vec!["assemble", "-o", "many"];
    args.extend(&names[..32]);
    assert_eq!(run(d, &args)["visuals"], 32);
}

#[test]
fn selected_batch_shot_uses_the_committed_edit_and_leaves_the_job_alone() {
    let root = tempdir().unwrap();
    let d = root.path();
    strike_media::png(
        &d.join("sample.png"),
        16,
        16,
        &[110, 47, 21, 255].repeat(256),
    )
    .unwrap();
    fs::write(
        d.join("stylized.fx"),
        "scene A dur=1 size=96x64\nmark hit .2\nsprite star at=hit dur=.4 path=sample.png",
    )
    .unwrap();
    fs::write(d.join("shots.batch"),"shot spark stylized.fx\nshot plain @strike\npass proof\n frame -a hit --size 96x64\npass finish\n frame -a hit --size 96x64 -s hit.at=500ms\n").unwrap();
    run(
        d,
        &["batch", "run", "shots.batch", "--manual", "-o", "studio"],
    );
    fs::remove_file(d.join("sample.png")).unwrap();
    run(
        d,
        &[
            "batch",
            "approve",
            "studio",
            "proof",
            "--only",
            "spark",
            "-s",
            "spark:hit.at=350ms",
        ],
    );
    let job = "studio/shots/spark";
    let status = run(d, &["status", job]);
    let file = Path::new(status["scene"].as_str().unwrap());
    let before = fs::read(file).unwrap();
    run(d, &["assemble", job, "-o", "kit"]);
    assert_eq!(scene(&d.join("kit/scene.fx")).marks["hit"], 0.35);
    assert_eq!(fs::read(file).unwrap(), before);
    let nested = "studio/shots/spark/new/kit";
    command(d, &["assemble", job, "-o", nested], false);
    assert!(!d.join("studio/shots/spark/new").exists());
    run(d, &["batch", "approve", "studio", "finish"]);
    run(
        d,
        &[
            "assemble",
            "one=studio/shots/spark",
            "two@3f=@strike",
            "-o",
            "done",
        ],
    );
    assert_eq!(scene(&d.join("done/scene.fx")).marks["one_hit"], 0.35);
    let control = d.join(job).join("control");
    fs::remove_file(&control).unwrap();
    reject(d, &[job], "control");
    assert!(!control.exists());
    fs::write(control, "").unwrap();
    fs::write(file, b"scene changed").unwrap();
    reject(d, &[job], "committed scene changed");
    assert_eq!(fs::read(file).unwrap(), b"scene changed");
}

#[test]
fn twelve_staggered_petals_overlap_on_one_clock() {
    let root = tempdir().unwrap();
    let d = root.path();
    let petal = include_str!("../examples/assembly/petal.fx");
    let inputs: Vec<_> = (0_i32..12)
        .map(|n| {
            let start = 30 * n;
            let doc = Document::parse(petal)
                .unwrap()
                .patch(&[
                    format!(
                        "turn.value=~{},{start},{},{}",
                        start - 24,
                        start + 11,
                        start + 29
                    ),
                    format!(
                        "hue.value=#{}",
                        ["ffa441", "fb5266", "ec3162"][(n % 3) as usize]
                    ),
                    format!("snap.pitch={}", 10 - n * 2),
                    format!("scene.seed={}", 35 + n),
                ])
                .unwrap();
            fs::write(d.join(format!("{n}.fx")), doc.text()).unwrap();
            format!("p{n}@{n}f={n}.fx")
        })
        .collect();
    let mut args = vec!["assemble", "-o", "bloom"];
    args.extend(inputs.iter().map(String::as_str));
    let reply = run(d, &args);
    assert_eq!(reply["hits"].as_array().unwrap().len(), 12);
    assert_eq!(
        fs::read_to_string(d.join("bloom/scene.fx")).unwrap(),
        include_str!("../examples/assembly/bloom.fx").replace("\r\n", "\n")
    );
    let combined = scene(&d.join("bloom/scene.fx"));
    let time = combined.time("37f").unwrap();
    assert_eq!(combined.frame_count(), 107);
    assert_eq!(
        combined
            .layers
            .iter()
            .filter(|v| v.start <= time && v.end() > time)
            .count(),
        48
    );
    assert_eq!(
        combined
            .sounds
            .iter()
            .filter(|s| s.start == combined.marks["p11_hit"] && s.id == "p11_snap")
            .count(),
        1
    );
}

#[test]
fn limits_apply_to_combined_work_not_just_each_member() {
    let root = tempdir().unwrap();
    let d = root.path();
    fs::write(d.join("chip.obj"), "v 0 0 0\nv 1 0 0\nv 1 1 1\nf 1 2 3\n").unwrap();
    for (row, capacity, error) in [
        ("mark t 1f", 254, "256 scene statements"),
        ("sfx t crack", 96, "96 sound cues"),
        ("sparks t count=20000", 5, "100000"),
        ("fire t grid=256", 12, "786432"),
        ("mesh t path=chip.obj", 16, "16 layers"),
    ] {
        let body = (0..capacity)
            .map(|i| row.replacen(" t", &format!(" t{i}"), 1))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(d.join("many.fx"), format!("scene many\n{body}")).unwrap();
        fs::write(d.join("one.fx"), format!("scene one\n{row}")).unwrap();
        run(
            d,
            &["assemble", "a=many.fx", "-o", &format!("ok{capacity}")],
        );
        reject(d, &["a=many.fx", "b=one.fx"], error);
    }
    fs::write(
        d.join("one.fx"),
        "scene invalid\nmesh chip path=chip.obj clip=Missing",
    )
    .unwrap();
    reject(d, &["one.fx"], "unknown clip");
}
