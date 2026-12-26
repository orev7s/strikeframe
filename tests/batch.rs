//! Exercise the installed-style CLI in fresh processes and independent working directories.
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

fn fx(root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_fx"));
    cmd.current_dir(root)
        .args(args)
        .env("RAYON_NUM_THREADS", "2");
    cmd
}

fn batch(root: &Path, args: &[&str]) -> Command {
    let mut cmd = fx(root, &["batch"]);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd
}

fn rows(out: Output) -> Vec<Value> {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            assert!(line.len() < 2048);
            serde_json::from_str(line).unwrap()
        })
        .collect()
}

fn one(out: Output) -> Value {
    let rows = rows(out);
    assert_eq!(rows.len(), 1, "{rows:?}");
    rows.into_iter().next().unwrap()
}

fn ok(root: &Path, args: &[&str]) -> Value {
    one(batch(root, args).output().unwrap())
}

fn fail(root: &Path, args: &[&str]) -> String {
    let out = batch(root, args).output().unwrap();
    assert!(!out.status.success(), "{args:?} unexpectedly succeeded");
    let e: Value = serde_json::from_slice(&out.stderr).unwrap();
    e["error"].as_str().unwrap().into()
}

fn input(root: &Path, manifest: &str, args: &[&str]) -> Output {
    let mut run = batch(root, args).stdin(Stdio::piped()).spawn().unwrap();
    run.stdin
        .take()
        .unwrap()
        .write_all(manifest.as_bytes())
        .unwrap();
    run.wait_with_output().unwrap()
}

fn path(v: &Value) -> PathBuf {
    PathBuf::from(v.as_str().unwrap())
}

fn read(p: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}

fn index(reply: &Value) -> Value {
    let report = path(&reply["report"]);
    let root = report.parent().unwrap();
    let data = read(&report);
    assert_eq!(root.join(path(&data["preview"])), path(&reply["preview"]));
    assert!(path(&reply["preview"]).is_file());
    for shot in data["shots"].as_array().unwrap() {
        assert!(root.join(path(&shot["job"])).is_dir());
        if !matches!(shot["state"].as_str(), Some("waiting" | "done")) {
            continue;
        }
        for key in ["preview", "scene", "tile"] {
            let p = path(&shot[key]);
            assert!(p.is_relative() && root.join(&p).is_file(), "{p:?}");
        }
        let dir = root.join(path(&shot["dir"]));
        for file in shot["artifacts"].as_array().unwrap() {
            assert!(dir.join(path(file)).exists());
        }
        for key in ["mix", "review", "manifest"] {
            if let Some(p) = shot[key].as_str() {
                assert!(dir.join(p).is_file());
            }
        }
    }
    data
}

#[test]
fn twelve_in_flight_one_reply_one_decision_and_portable_evidence() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let sample = batch(root, &["example"]).output().unwrap();
    assert!(sample.status.success());
    assert_eq!(sample.stdout, include_bytes!("../examples/studio.batch"));
    let manifest = String::from_utf8(sample.stdout).unwrap();
    let check = one(input(root, &manifest, &["check", "-"]));
    assert_eq!(check["shots"], 12);
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    let proof = one(input(
        root,
        &manifest,
        &["run", "-", "-o", "art", "-j", "12", "--manual"],
    ));
    assert_eq!(proof["state"], "waiting");
    assert_eq!(proof["jobs"], 12);
    assert_eq!(proof["completed"], 12);
    assert!((2..=12).contains(&proof["peak"].as_u64().unwrap()));
    let data = index(&proof);
    let shots = data["shots"].as_array().unwrap();
    assert_eq!(shots.len(), 12);
    assert_eq!(shots[0]["name"], "strike");
    assert_eq!(shots[11]["name"], "tide");
    assert!(shots.windows(2).any(|pair| {
        let a = &pair[0];
        let b = &pair[1];
        a["start_us"].as_u64().unwrap()
            < b["start_us"].as_u64().unwrap() + b["elapsed_us"].as_u64().unwrap()
            && b["start_us"].as_u64().unwrap()
                < a["start_us"].as_u64().unwrap() + a["elapsed_us"].as_u64().unwrap()
    }));
    assert_eq!(ok(root, &["resume", "art"]), proof);
    assert_eq!(ok(root, &["stop", "art"]), proof);
    let original = fs::read(root.join("art/batch.json")).unwrap();
    for bad in [
        &["approve", "art", "finish"][..],
        &["approve", "art", "proof", "--only", "ink,missing"],
        &["approve", "art", "proof", "--only", "ink,ink"],
        &[
            "approve",
            "art",
            "proof",
            "--only",
            "frost",
            "-s",
            "strike:blade.width=.65",
        ],
        &[
            "approve",
            "art",
            "proof",
            "-s",
            "strike:blade.width=.65",
            "-s",
            "frost:hit.at=25s",
        ],
    ] {
        fail(root, bad);
        assert_eq!(fs::read(root.join("art/batch.json")).unwrap(), original);
        assert!(!root.join("art/shots/strike/002-finish").exists());
    }
    let saved = fs::read(path(&proof["preview"])).unwrap();
    fs::write(path(&proof["preview"]), b"bad").unwrap();
    fail(root, &["approve", "art", "proof"]);
    fs::write(path(&proof["preview"]), &saved).unwrap();
    let moved = root.join("new name");
    fs::rename(root.join("art"), &moved).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let job = moved.to_str().unwrap();
    let observed = ok(elsewhere.path(), &["status", job]);
    assert_eq!(index(&observed), data);
    assert_eq!(ok(elsewhere.path(), &["resume", job]), observed);
    let untouched = moved.join("shots/ink/state.json");
    let prior = fs::read(&untouched).unwrap();
    let revised = ok(
        elsewhere.path(),
        &[
            "approve",
            job,
            "proof",
            "--only",
            "strike",
            "-s",
            "strike:blade.width=.6",
            "-s",
            "strike:knock.gain_db=-8,-10",
        ],
    );
    assert_eq!(revised["pass"], "finish");
    assert_eq!(revised["selected"], 1);
    assert_eq!(revised["state"], "waiting");
    let row = &index(&revised)["shots"][0];
    let scene = fs::read_to_string(moved.join(path(&row["scene"]))).unwrap();
    assert!(scene.contains("width=.6") && scene.contains("gain_db=-8,-10"));
    fail(root, &["approve", job, "proof"]);
    fail(
        root,
        &["approve", job, "finish", "-s", "strike:blade.width=.5"],
    );
    let done = ok(root, &["approve", job, "finish"]);
    assert_eq!(done["state"], "done");
    assert_eq!(index(&done)["shots"][0]["state"], "done");
    assert_eq!(done, ok(root, &["resume", job]));
    assert_eq!(fs::read(untouched).unwrap(), prior);
    assert_eq!(fs::read(path(&observed["preview"])).unwrap(), saved);
    assert!(!moved.join("shots/ink/002-finish").exists());
}

#[test]
fn textured_proofs_fit_twelve_and_resize_from_the_verified_snapshot() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let model = include_bytes!("../examples/mesh/sunwing.glb");
    fs::write(root.join("wing.glb"), model).unwrap();
    fs::write(
        root.join("rig.fx"),
        "scene Studio size=384x256\nmesh prop path=wing.glb clip=Unfurl dur=2\nlight key type=area shadow=0,1,0 dur=2\n",
    )
    .unwrap();
    let mut plan = (0..12)
        .map(|i| format!("shot w{i} rig.fx at={}ms\n", 600 + 40 * i))
        .collect::<String>();
    plan.push_str("pass proof\nframe -a {at}\npass finish\nframe -a {at}\n");
    let proof = one(input(
        root,
        &plan,
        &["run", "-", "-o", "job", "--manual", "--jobs", "12"],
    ));
    assert_eq!(proof["jobs"], 12);
    assert_eq!(proof["completed"], 12);
    fs::remove_file(root.join("wing.glb")).unwrap();
    let saved = root.join("job/shots/w0/assets/0000.glb");
    fs::write(&saved, b"changed").unwrap();
    let args = [
        "approve",
        "job",
        "proof",
        "--only",
        "w0,w1,w2",
        "-s",
        "w0:scene.size=1440x900",
        "-s",
        "w1:scene.size=1440x900",
        "-s",
        "w2:scene.size=1440x900",
    ];
    let state = fs::read(root.join("job/batch.json")).unwrap();
    assert!(fail(root, &args).contains("changed"));
    assert_eq!(fs::read(root.join("job/batch.json")).unwrap(), state);
    fs::write(&saved, model).unwrap();
    assert_eq!(ok(root, &["resume", "job"]), proof);
    let finish = ok(root, &args);
    assert_eq!(finish["completed"], 3);
    assert!(finish["jobs"].as_u64().unwrap() < 3);
    assert!(finish["limit"].is_string());
    assert!(!root.join("job/shots/w3/002-finish").exists());
    assert_eq!(ok(root, &["resume", "job"]), finish);
}

#[test]
fn later_asset_changes_and_cached_meshes_keep_conservative_costs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for name in ["a.glb", "b.glb"] {
        fs::write(
            root.join(name),
            include_bytes!("../examples/mesh/tidefan.glb"),
        )
        .unwrap();
    }
    // All snapshots are prepared before the proof, including temporary
    // variants in later passes. These two paths may be different at render.
    let src = "shot single\nscene One\nmesh prop path=a.glb\npass proof\nframe -a .2 --size 96x64\npass next\n";
    for (out, steps, fallback) in [
        (
            "cached",
            "frame -a .2 --size 96x64\nframe -a .3 --size 96x64",
            [false, true],
        ),
        (
            "alternate",
            "frame -a .2 --size 96x64 -s prop.path=b.glb",
            [true, true],
        ),
    ] {
        one(input(
            root,
            &format!("{src}{steps}"),
            &["run", "-", "-o", out, "--manual"],
        ));
        let state = read(root.join(out).join("batch.json"));
        for (i, large) in fallback.into_iter().enumerate() {
            let bytes = state[0]["shots"][0]["costs"][i].as_u64().unwrap();
            assert_eq!(bytes >= 96 << 20, large, "{out} pass {i}");
        }
    }
}

#[test]
fn native_quality_with_nested_rayon_and_temporary_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(
        root.join("custom scene.fx"),
        "scene Custom dur=.34s\nmark hit .1s\nflash star at=hit\nsfx hitA impact at=hit dur=200ms",
    )
    .unwrap();
    let src = "shot original 'custom scene.fx' at=hit+1f\nshot slash @strike at=hit+2f red.value=#4cf\nshot spark @storm\npass first\nframe -a {at} --samples 3 --size 240x160 --transparent -s scene.bloom=.42\npass second\nframe -a hit --size 240x160 --reverse\naudio\n";
    let mut baseline = vec![];
    for jobs in ["1", "2", "4"] {
        let replies = rows(input(root, src, &["run", "-", "-o", jobs, "--jobs", jobs]));
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0]["pass"], "first");
        assert_eq!(replies[1]["state"], "done");
        let dir = root.join(jobs);
        let mut bytes = vec![];
        for reply in &replies {
            assert!(reply["peak"].as_u64().unwrap() <= jobs.parse().unwrap());
            let data = index(reply);
            for row in data["shots"].as_array().unwrap() {
                bytes.push(fs::read(dir.join(path(&row["preview"]))).unwrap());
                if let Some(mix) = row["mix"].as_str() {
                    bytes.push(fs::read(dir.join(path(&row["dir"])).join(mix)).unwrap());
                }
            }
        }
        if baseline.is_empty() {
            baseline = bytes;
        } else {
            assert_eq!(bytes, baseline);
        }
    }
    one(fx(
        root,
        &[
            "frame",
            "custom scene.fx",
            "-a",
            "hit+1f",
            "--samples",
            "3",
            "--transparent",
            "--size",
            "240x160",
            "-s",
            "scene.bloom=.42",
            "-o",
            "raw.png",
        ],
    )
    .output()
    .unwrap());
    one(fx(root, &["audio", "custom scene.fx", "-o", "raw.wav"])
        .output()
        .unwrap());
    assert_eq!(baseline[0], fs::read(root.join("raw.png")).unwrap());
    assert_eq!(baseline[4], fs::read(root.join("raw.wav")).unwrap());
}

#[test]
fn invalid_inputs_never_publish_partial_batches() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for s in [
        "shot ../escape @strike",
        "shot /tmp @storm",
        "shot CON @strike",
        "shot A @strike\nshot a @frost",
        "shot a @strike at='hit -o other'",
        "shot a @strike\npass {at}\nframe",
        "shot a @strike\npass p\nframe -o ../bad.png",
        "shot a @strike\npass p\nrender -o /tmp/out.avi",
        "shot test\nscene Mine\npass bad\nsh",
        "shot a @strike\npass p\nframe -a missing",
    ] {
        let out = input(root, s, &["run", "-", "-o", "job"]);
        assert!(!out.status.success(), "{s}");
        assert!(!root.join("job").exists());
    }
    let out = input(
        root,
        "shot missing @unknown\nshot typo @strike blade.wdth=3",
        &["check", "-"],
    );
    let e = String::from_utf8(out.stderr).unwrap();
    assert!(
        !out.status.success() && e.contains("missing") && e.contains("typo"),
        "{e}"
    );
    fail(root, &["run", "-", "-o", "work", "--jobs", "0"]);
    fail(root, &["run", "-", "-o", "work", "--jobs", "33"]);
    fail(
        root,
        &["run", "-", "-o", "work", "--delay-ms", "10", "--manual"],
    );
}

const SMALL: &str = "shot left @strike\nshot right @storm\npass draft\nframe --size 120x80\npass cut\nframe --size 180x120\n";

#[test]
fn failed_worker_retry_preserves_successful_siblings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    one(input(root, SMALL, &["run", "-", "-o", "job", "--manual"]));
    let obstruction = root.join("job/shots/right/002-cut");
    fs::write(&obstruction, b"foreign file").unwrap();
    let out = batch(
        root,
        &["approve", "job", "draft", "-s", "left:blade.width=~"],
    )
    .output()
    .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("shot 'right'")
    );
    let failed: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(failed["failed"], 1);
    assert_eq!(failed["state"], "failed");
    assert_eq!(index(&failed)["shots"][0]["state"], "waiting");
    let intact = root.join("job/shots/left/002-cut/001-frame/receipt.json");
    let modified = intact.metadata().unwrap().modified().unwrap();
    assert_eq!(fs::read(&obstruction).unwrap(), b"foreign file");
    fs::remove_file(obstruction).unwrap();
    let gate = ok(root, &["resume", "job"]);
    assert_eq!(gate["pass"], "cut");
    assert_eq!(gate["completed"], 2);
    assert_eq!(gate["state"], "waiting");
    assert_eq!(intact.metadata().unwrap().modified().unwrap(), modified);
    assert_eq!(ok(root, &["resume", "job"]), gate);
}

#[test]
fn audio_proof_uses_snapshot_after_assets_move() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let source = root.join("folder/scenes");
    fs::create_dir_all(&source).unwrap();
    strike_media::wav(&source.join("clip one.wav"), &[[0.1, -0.1]; 4800]).unwrap();
    fs::write(
        source.join("voice.fx"),
        "scene Voice dur=.5s\nmark hit 100ms\nsfx cue sample at=hit path='clip one.wav' dur=100ms",
    )
    .unwrap();
    fs::write(
        root.join("folder/takes.batch"),
        "shot cue scenes/voice.fx\nshot other @airlock",
    )
    .unwrap();
    let proof = ok(
        root,
        &["run", "folder/takes.batch", "-o", "sound", "--manual"],
    );
    fs::remove_dir_all(root.join("folder")).unwrap();
    let data = index(&proof);
    for row in data["shots"].as_array().unwrap() {
        assert!(path(&row["tile"]).ends_with("sound.png"));
        assert!(row["mix"].is_string());
    }
    let scene = path(&data["shots"][0]["scene"]);
    one(fx(
        &root.join("sound"),
        &["audio", scene.to_str().unwrap(), "-o", "again.wav"],
    )
    .output()
    .unwrap());
    let wav = root
        .join("sound")
        .join(path(&data["shots"][0]["dir"]))
        .join(path(&data["shots"][0]["mix"]));
    assert_eq!(
        fs::read(wav).unwrap(),
        fs::read(root.join("sound/again.wav")).unwrap()
    );
    assert_eq!(ok(root, &["approve", "sound", "proof"])["state"], "done");
}

fn wait_for(child: &mut Child, path: &Path) {
    let limit = Instant::now() + Duration::from_secs(60);
    while !path.exists() {
        assert!(
            child.try_wait().unwrap().is_none() && Instant::now() < limit,
            "waiting for {path:?}"
        );
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn kill_and_stop_during_export_reuse_real_frames_and_exact_consent() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let src = SMALL.replace(
        "frame --size 180x120",
        "sequence --size 216x144 --samples 2\nframe --size 120x80",
    );
    one(input(
        root,
        &src,
        &["run", "-", "-o", "job", "--manual", "--jobs", "1"],
    ));
    let mut run = batch(
        root,
        &[
            "approve",
            "job",
            "draft",
            "--only",
            "left",
            "-s",
            "left:blade.width=~",
        ],
    )
    .spawn()
    .unwrap();
    let dir = root.join("job/shots/left/002-cut");
    let spool = dir.join("frames-001");
    wait_for(&mut run, &spool.join("00002.crc"));
    run.kill().unwrap();
    run.wait().unwrap();
    assert_eq!(ok(root, &["status", "job"])["state"], "paused");
    fail(root, &["approve", "job", "draft"]);
    let mut retry = batch(root, &["resume", "job"]).spawn().unwrap();
    wait_for(&mut retry, &spool.join("00006.crc"));
    assert!(fail(root, &["resume", "job"]).contains("already running"));
    assert_eq!(ok(root, &["stop", "job"])["state"], "stopping");
    assert_eq!(one(retry.wait_with_output().unwrap())["state"], "paused");
    let result = ok(root, &["resume", "job"]);
    assert_eq!(result["state"], "waiting");
    assert_eq!(result["selected"], 1);
    assert_eq!(result["pass"], "cut");
    assert!(
        read(dir.join("001-sequence/result.json"))["reused_frames"]
            .as_u64()
            .unwrap()
            >= 7
    );
    assert!(!root.join("job/shots/right/002-cut").exists());
    assert_eq!(ok(root, &["resume", "job"]), result);
}

#[test]
fn delay_flushes_before_more_work_and_closed_pipe_leaves_gate_replayable() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("shots"), SMALL).unwrap();
    let mut run = batch(root, &["run", "shots", "-o", "auto", "--delay-ms", "800"])
        .spawn()
        .unwrap();
    let mut stream = BufReader::new(run.stdout.take().unwrap());
    let mut line = String::new();
    stream.read_line(&mut line).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&line).unwrap()["state"],
        "delay"
    );
    assert!(!root.join("auto/shots/left/002-cut").exists());
    ok(root, &["stop", "auto"]);
    assert!(run.wait().unwrap().success());
    let pause = ok(root, &["status", "auto"]);
    assert_eq!(pause["state"], "paused");
    assert_eq!(ok(root, &["resume", "auto"])["state"], "done");

    let mut disconnected = batch(root, &["run", "-", "-o", "lost"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    drop(disconnected.stdout.take());
    disconnected
        .stdin
        .take()
        .unwrap()
        .write_all(SMALL.as_bytes())
        .unwrap();
    assert!(!disconnected.wait().unwrap().success());
    assert!(!root.join("lost/shots/right/002-cut").exists());
    let replay = rows(batch(root, &["resume", "lost"]).output().unwrap());
    assert_eq!(replay.len(), 2);
    assert_eq!(replay[0]["pass"], "draft");
    assert_eq!(replay[1]["state"], "done");
}

#[test]
fn timed_inspection_prefers_a_sound_chart_only_for_pure_audio() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    strike_media::png(
        &root.join("photo.png"),
        96,
        64,
        &[8, 48, 71, 255].repeat(96 * 64),
    )
    .unwrap();
    let src = "shot vault @airlock
shot quiet
scene Quiet
mark hit 500ms
flash late at=hit+30f
sfx sound impact at=hit
shot background
scene Back
plate bg path=photo.png
mark hit 500ms
sfx sound impact at=hit
pass proof
  inspect -a hit-6f,hit,hit+12f --size 288x192";
    let data = index(&one(input(root, src, &["run", "-", "-o", "mix"])));
    let rows = &data["shots"];
    assert!(path(&rows[0]["tile"]).ends_with("sound.png"));
    assert!(path(&rows[0]["preview"]).ends_with("sheet.png"));
    for i in [1, 2] {
        assert!(!path(&rows[i]["tile"]).ends_with("sound.png"));
    }
}

#[test]
fn swapped_shots_and_changed_snapshots_fail_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let proof = one(input(root, SMALL, &["run", "-", "-o", "job", "--manual"]));
    let left = root.join("job/shots/left");
    let right = root.join("job/shots/right");
    let swap = || {
        fs::rename(&left, root.join("temp")).unwrap();
        fs::rename(&right, &left).unwrap();
        fs::rename(root.join("temp"), &right).unwrap();
    };
    let assert_blocked = || {
        fail(root, &["resume", "job"]);
        fail(root, &["approve", "job", "draft"]);
        assert!(!left.join("002-cut").exists());
        assert!(!right.join("002-cut").exists());
    };
    swap();
    assert_blocked();
    swap();
    let snapshot = right.join("snapshot.json");
    let original = fs::read(&snapshot).unwrap();
    fs::write(&snapshot, b"damaged").unwrap();
    assert_blocked();
    fs::write(&snapshot, original).unwrap();
    #[cfg(unix)]
    {
        let outside = root.join("outside");
        fs::rename(&right, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &right).unwrap();
        assert_blocked();
        fs::remove_file(&right).unwrap();
        fs::rename(outside, &right).unwrap();
    }
    assert_eq!(ok(root, &["resume", "job"]), proof);
}

#[test]
fn one_invalid_shared_command_reports_every_shot_but_only_one_diagnostic() {
    let tmp = tempfile::tempdir().unwrap();
    let bad = SMALL.replace("frame --size 180x120", "frame --samples 99");
    let result = input(tmp.path(), &bad, &["check", "-"]);
    assert!(!result.status.success());
    let text = String::from_utf8(result.stderr).unwrap();
    assert!(text.contains("left") && text.contains("right"));
    assert_eq!(text.matches("--samples must be").count(), 1);
}
