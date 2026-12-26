//! Real scene-relative PNGs, arbitrary frame seeks and durable pass inputs.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use strikeframe::{
    render::{Engine, View},
    scene::{Backdrop, Document, Scene},
};

fn scene(dir: &Path, body: &str) -> Scene {
    let doc = Document::parse(&format!("scene test size=96x64 dur=1s fps=30\n{body}")).unwrap();
    Scene::compile(&doc, dir).unwrap()
}

fn png(dir: &Path, name: &str, rgba: [u8; 4]) {
    strike_media::png(&dir.join(name), 96, 64, &rgba.repeat(96 * 64)).unwrap();
}

fn cli(dir: &Path, args: &[&str], success: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_fx"))
        .args(args)
        .current_dir(dir)
        .env("RAYON_NUM_THREADS", "2")
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{args:?} {out:?}");
    serde_json::from_slice(if success { &out.stdout } else { &out.stderr }).unwrap()
}

fn ok(dir: &Path, args: &[&str]) -> Value {
    cli(dir, args, true)
}

fn fail(dir: &Path, args: &[&str]) -> String {
    cli(dir, args, false)["error"].as_str().unwrap().into()
}

#[test]
fn mixed_fps_seeks_hold_refresh_and_checked_exports() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let frames = dir.join("clean plates");
    fs::create_dir(&frames).unwrap();
    for i in 10..=16 {
        png(&frames, &format!("{i:05}.png"), [i, 25, 36, 174]);
    }
    // No manifest or directory listing selects paths.
    fs::write(frames.join("manifest.json"), b"not a manifest").unwrap();
    let s = scene(dir, "plate bg path='clean plates' first=10 frames=7 fps=24");
    let view = View::new(&s);
    let mut engine = Engine::new();
    let mut pinned = s.clone();
    pinned.plate = Some(s.plate.as_ref().unwrap().checked(dir).unwrap());
    for i in (0u32..30).rev().chain(0..30) {
        let time = i as f32 / 30.;
        let pic = engine.frame(&pinned, time, view).unwrap();
        assert_eq!(
            pic,
            [10 + (i * 24 / 30).min(6) as u8, 25, 36, 174].repeat(96 * 64)
        );
        assert_eq!(engine.metrics(&pic).unwrap().area_pct, 0.);
    }
    png(&frames, "00016.png", [246, 13, 0, 0]);
    assert!(
        engine
            .frame(&pinned, 1., view)
            .unwrap_err()
            .contains("changed")
    );
    assert_eq!(
        engine.frame(&s, 1., view).unwrap(),
        [246, 13, 0, 0].repeat(96 * 64)
    );
    fs::remove_file(frames.join("00016.png")).unwrap();
    assert!(
        engine
            .frame(&s, 1., view)
            .unwrap_err()
            .contains("00016.png")
    );
}

#[test]
fn identity_over_partial_alpha_matches_raw_effect_both_cameras() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let pixels: Vec<u8> = (0..96 * 64).flat_map(|i| [21, 158, 244, i as u8]).collect();
    strike_media::png(&dir.join("clean.png"), 96, 64, &pixels).unwrap();
    let s = scene(dir, "plate bg path=clean.png\nflash f at=300ms dur=220ms");
    let mut engine = Engine::new();
    let mut results = vec![];
    for reverse in [false, true] {
        let view = View {
            reverse,
            samples: 3,
            ..View::new(&s)
        };
        let clear = View {
            bg: Backdrop::Clear,
            ..view
        };
        let raw = engine.frame(&s, 0.32, clear).unwrap();
        let result = engine.frame(&s, 0.32, view).unwrap();
        assert_eq!(engine.neutral(view).unwrap(), pixels);
        assert_eq!(engine.frame(&s, 0.8, view).unwrap(), pixels);
        for ((src, dst), actual) in raw
            .as_chunks::<4>()
            .0
            .iter()
            .zip(pixels.as_chunks::<4>().0)
            .zip(result.as_chunks::<4>().0)
        {
            if src[3] == 0 {
                assert_eq!(actual, dst);
                continue;
            }
            let a = f64::from(src[3]) / 255.;
            let b = f64::from(dst[3]) / 255. * (1. - a);
            assert_eq!(actual[3], ((a + b) * 255.).round() as u8);
            for k in 0..3 {
                let expected = (f64::from(src[k]) * a + f64::from(dst[k]) * b) / (a + b);
                assert!((f64::from(actual[k]) - expected).abs() <= 0.500001);
            }
        }
        results.push(result);
    }
    assert_ne!(results[0], results[1]);
}

#[test]
fn resizing_and_clipping_preserve_light_at_transparent_edges() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    strike_media::png(
        &dir.join("tiny.png"),
        2,
        1,
        &[250, 43, 7, 255, 0, 0, 255, 0],
    )
    .unwrap();
    let s = scene(dir, "plate bg path=tiny.png");
    let mut engine = Engine::new();
    let resized = engine.frame(&s, 0., View::new(&s)).unwrap();
    for x in 24..72 {
        let sample = &resized[4 * x..][..4];
        assert_eq!(&sample[..3], &[250, 43, 7]);
        assert!(sample[3] > 0 && sample[3] < 255);
    }
    png(dir, "flat.png", [21, 66, 85, 255]);
    let s = scene(
        dir,
        "plate bg path=flat.png x=~0:.5,.5:.0625,1:-2 y=.5 scale=1,1,.25\nhalo fire at=0 dur=1s radius=1.4",
    );
    let view = View::new(&s);
    let partial = engine.frame(&s, 0.5, view).unwrap();
    assert!(engine.metrics(&partial).unwrap().touches_edge);
    let hidden = engine.frame(&s, 0.9, view).unwrap();
    assert_eq!(hidden, [21, 66, 85, 255].repeat(96 * 64));
    assert_ne!(
        engine
            .frame(
                &s,
                0.9,
                View {
                    bg: Backdrop::Clear,
                    ..view
                }
            )
            .unwrap(),
        vec![0; hidden.len()]
    );
}

#[test]
fn full_preflight_and_force_never_publish_over_inputs() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let file = "shot.fx";
    let source = "scene test size=96x64 dur=100ms fps=20\nplate bg path=. frames=3\n";
    fs::write(dir.join(file), source).unwrap();
    png(dir, "00000.png", [171, 2, 3, 255]);
    png(dir, "00001.png", [18, 42, 55, 255]);
    let old = fs::read(dir.join("00000.png")).unwrap();
    assert!(fail(dir, &["check", file]).contains("00002.png"));
    fs::write(dir.join("00002.png"), &old[..old.len() - 8]).unwrap();
    fs::write(dir.join("cut.avi"), b"keep").unwrap();
    for args in [
        &["check", file][..],
        &["patch", file, "bg.x=.6", "--in-place"],
        &["render", file, "-o", "cut.avi", "--force"],
        &["sequence", file, "-o", "all"],
    ] {
        assert!(fail(dir, args).contains("00002.png"));
    }
    assert_eq!(fs::read_to_string(dir.join(file)).unwrap(), source);
    assert_eq!(fs::read(dir.join("cut.avi")).unwrap(), b"keep");
    assert!(!dir.join("all").exists());
    // Proofs seek one frame, even when another declared frame is corrupt.
    ok(dir, &["frame", file, "-a", "0", "-o", "still.png"]);
    let err = fail(
        dir,
        &[
            "frame",
            file,
            "-s",
            "bg.first=1",
            "-s",
            "bg.frames=1",
            "-o",
            "./00000.png",
            "--force",
        ],
    );
    assert!(err.contains("input"), "{err}");
    assert_eq!(fs::read(dir.join("00000.png")).unwrap(), old);
    fs::write(
        dir.join("proof.plan"),
        "input shot.fx\npass one\nframe -a 0\n",
    )
    .unwrap();
    assert!(fail(dir, &["run", "proof.plan", "-o", "job"]).contains("00002.png"));
    assert!(!dir.join("job").exists());
}

#[test]
fn transparent_and_atlas_ignore_unavailable_plate_and_placement() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let common = "scene spark size=96x64 fps=15 dur=200ms\nflash f dur=200ms\n";
    fs::write(dir.join("raw.fx"), common).unwrap();
    fs::write(
        dir.join("shot.fx"),
        format!("{common}plate bg path=absent.png scale=8 x=3\n"),
    )
    .unwrap();
    for (verb, a, b, leaf) in [
        ("sequence", "seq1", "seq2", "00001.png"),
        ("atlas", "atlas1", "atlas2", "atlas.png"),
    ] {
        for (source, out) in [("raw.fx", a), ("shot.fx", b)] {
            let mut args = vec![verb, source, "--reverse", "--size", "96x64", "-o", out];
            if verb == "sequence" {
                args.push("--transparent");
            }
            ok(dir, &args);
        }
        for file in [leaf, "manifest.json"] {
            assert_eq!(
                fs::read(dir.join(a).join(file)).unwrap(),
                fs::read(dir.join(b).join(file)).unwrap()
            );
        }
    }
}

#[test]
fn approvals_can_only_use_copied_ranges_even_after_moving_the_job() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let shots = dir.join("shots");
    let take = shots.join("clean take");
    fs::create_dir_all(&take).unwrap();
    for i in 6..=11 {
        png(&take, &format!("{i:05}.png"), [20 * i, 18, 65, 195]);
    }
    let source = "scene test size=96x64 dur=300ms fps=30
let take 'clean take'
let start 6
plate back path=$take first=$start frames=3 fps=20 x=.4,.6
mark hit 3f
flash pop at=hit dur=110ms
";
    fs::write(shots.join("input.fx"), source).unwrap();
    fs::write(
        dir.join("story.plan"),
        "input shots/input.fx
pass draft
frame -a hit
pass finish
frame -s start.value=8
sequence
",
    )
    .unwrap();
    let overrides = ["-s", "start.value=7", "-s", "back.y=.5,.45"];
    let mut export = vec!["sequence", "shots/input.fx", "-o", "expected"];
    export.extend(overrides);
    ok(dir, &export);
    let first = ok(dir, &["run", "story.plan", "--manual", "-o", "cuts"]);
    assert_eq!(first["state"], "waiting");
    let proof = fs::read(first["preview"].as_str().unwrap()).unwrap();
    let assets = dir.join("cuts/assets/plate0000");
    assert_eq!(fs::read_dir(&assets).unwrap().count(), 5);
    let saved = assets.join("00010.png");
    let original = fs::read(&saved).unwrap();
    fs::write(&saved, b"wrong").unwrap();
    assert!(fail(dir, &["resume", "cuts"]).contains("00010.png"));
    fs::write(&saved, original).unwrap();
    fs::rename(dir.join("cuts"), dir.join("moved")).unwrap();
    fs::remove_dir_all(shots).unwrap();
    fs::remove_file(dir.join("story.plan")).unwrap();
    let cwd = dir.join("elsewhere");
    fs::create_dir(&cwd).unwrap();
    let job = "../moved";
    let cursor = dir.join("moved/state.json");
    let gate = fs::read(&cursor).unwrap();
    for edit in ["start.value=9", "take.value=/unsaved"] {
        let err = fail(&cwd, &["approve", job, "draft", "-s", edit]);
        assert!(err.contains("outside the snapshot"), "{err}");
        assert_eq!(fs::read(&cursor).unwrap(), gate);
    }
    let mut approve = vec!["approve", job, "draft"];
    approve.extend(overrides);
    let next = ok(&cwd, &approve);
    assert_eq!(next["pass"], "finish");
    assert_eq!(ok(&cwd, &["approve", job, "finish"])["state"], "done");
    let run = dir.join("moved/002-finish/002-sequence/frames");
    for item in fs::read_dir(dir.join("expected")).unwrap() {
        let item = item.unwrap();
        assert_eq!(
            fs::read(item.path()).unwrap(),
            fs::read(run.join(item.file_name())).unwrap()
        );
    }
    assert_eq!(
        fs::read(dir.join("moved/001-draft/001-frame/frame.png")).unwrap(),
        proof
    );
}

#[test]
fn still_variants_keep_copy_after_originals_are_replaced() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    png(dir, "blue sky.png", [20, 70, 210, 255]);
    png(dir, "green sky.png", [10, 128, 42, 90]);
    let expected = fs::read(dir.join("green sky.png")).unwrap();
    fs::write(
        dir.join("scene.fx"),
        "scene test size=96x64\nplate back path='blue sky.png'\n",
    )
    .unwrap();
    fs::write(
        dir.join("sky.plan"),
        "input scene.fx\npass pick\nframe\npass deliver\nframe -s 'back.path=green sky.png'\n",
    )
    .unwrap();
    ok(dir, &["run", "sky.plan", "-o", "review", "--manual"]);
    fs::remove_file(dir.join("blue sky.png")).unwrap();
    png(dir, "green sky.png", [35, 80, 255, 255]);
    let next = ok(dir, &["approve", "review", "pick"]);
    assert_eq!(
        fs::read(next["preview"].as_str().unwrap()).unwrap(),
        expected
    );
    assert_eq!(ok(dir, &["approve", "review", "deliver"])["state"], "done");
}

#[test]
fn temporary_overrides_cannot_clobber_the_session_plate() {
    use std::io::Write;
    use std::process::Stdio;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    png(dir, "a.png", [7, 32, 113, 255]);
    png(dir, "b.png", [21, 97, 37, 182]);
    let original = fs::read(dir.join("a.png")).unwrap();
    let active = fs::read(dir.join("b.png")).unwrap();
    fs::write(
        dir.join("shot.fx"),
        "scene test size=96x64\nplate back path=a.png\n",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_fx"))
        .args(["session", "shot.fx"])
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"set back.path=b.png\nframe -o a.png --force\nframe -s back.path=a.png -o b.png --force\nframe -o live.png\n").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let rows: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows.len(), 4);
    assert!(rows[1]["error"].as_str().unwrap().contains("input"));
    assert!(rows[2]["error"].as_str().unwrap().contains("input"));
    assert_eq!(fs::read(dir.join("a.png")).unwrap(), original);
    assert_eq!(fs::read(dir.join("b.png")).unwrap(), active);
    assert_eq!(fs::read(dir.join("live.png")).unwrap(), active);
}
