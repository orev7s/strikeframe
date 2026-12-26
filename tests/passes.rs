//! Real processes, native rendering and filesystem boundaries. No test hooks.
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scene test size=96x64 dur=400ms fps=20 seed=32
mark hit 100ms
flash glint at=hit dur=130ms power=1
sfx tap impact at=hit dur=150ms
";

fn fixture(plan: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("source.fx"), SOURCE).unwrap();
    fs::write(
        root.path().join("job.plan"),
        format!("input source.fx\n{plan}"),
    )
    .unwrap();
    root
}

fn fx(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_fx"));
    cmd.current_dir(dir)
        .args(args)
        .env("RAYON_NUM_THREADS", "2");
    cmd
}

fn parse_output(output: Output) -> Vec<Value> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn ok(dir: &Path, args: &[&str]) -> Value {
    let mut rows = parse_output(fx(dir, args).output().unwrap());
    assert_eq!(rows.len(), 1, "{rows:?}");
    rows.pop().unwrap()
}

fn fail(dir: &Path, args: &[&str]) -> String {
    let out = fx(dir, args).output().unwrap();
    assert!(!out.status.success(), "{args:?} unexpectedly succeeded");
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    err["error"].as_str().unwrap().into()
}

fn path(value: &Value) -> PathBuf {
    PathBuf::from(value.as_str().unwrap())
}

fn artifacts(row: &Value) {
    assert!(path(&row["preview"]).is_file());
    for file in row["artifacts"].as_array().unwrap() {
        assert!(
            path(&row["dir"]).join(path(file)).exists(),
            "missing {file} in {row}"
        );
    }
}

fn wait_file(child: &mut Child, path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(45);
    while !path.exists() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "process exited before {}",
            path.display()
        );
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {}",
            path.display()
        );
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn manual_gates_survive_eof_validate_edits_and_never_replay() {
    let root = fixture(
        "pass first\ncheck\nframe -a hit -o 'at hit.png'\npass last\nset tap.pitch=-3\ncompare -s glint.power=.4\naudio --stems tracks\n",
    );
    let dir = root.path();
    let job = "it's a $job";
    let first = ok(dir, &["run", "job.plan", "-o", job, "--manual"]);
    artifacts(&first);
    assert_eq!(first["state"], "waiting");
    assert_eq!(first["next"], "last");
    assert!(
        first["approve"]
            .as_str()
            .unwrap()
            .ends_with("it'\\''s a $job' first")
    );
    let original = fs::read(path(&first["preview"])).unwrap();
    fs::remove_file(dir.join("job.plan")).unwrap();
    fs::remove_file(dir.join("source.fx")).unwrap();
    assert_eq!(ok(dir, &["status", job]), first);
    assert_eq!(ok(dir, &["resume", job]), first);
    assert_eq!(ok(dir, &["stop", job]), first);
    fail(dir, &["approve", job, "last"]);
    fail(dir, &["approve", job, "first", "-s", "glint.power=-1"]);
    fail(
        dir,
        &[
            "approve",
            job,
            "first",
            "-s",
            "tap.pitch=1",
            "-s",
            "tap.pitch=2",
        ],
    );
    assert_eq!(ok(dir, &["resume", job]), first);
    assert!(!dir.join(job).join("002-last").exists());

    let elsewhere = tempfile::tempdir().unwrap();
    let absolute = dir.join(job);
    let last = ok(
        elsewhere.path(),
        &[
            "approve",
            absolute.to_str().unwrap(),
            "first",
            "-s",
            "glint.power=~",
        ],
    );
    artifacts(&last);
    assert_eq!(last["pass"], "last");
    assert_eq!(last["state"], "waiting");
    assert_eq!(ok(dir, &["resume", job]), last);
    fail(dir, &["approve", job, "first"]);
    fail(dir, &["approve", job, "last", "-s", "tap.pitch=2"]);
    assert_eq!(ok(dir, &["approve", job, "last"])["state"], "done");
    assert_eq!(ok(dir, &["resume", job])["state"], "done");
    fail(dir, &["approve", job, "last"]);
    assert_eq!(fs::read(path(&first["preview"])).unwrap(), original);
    let source = fs::read_to_string(path(&last["dir"]).join("003-audio/scene.fx")).unwrap();
    assert!(!source.contains("power="));
    assert!(source.contains("pitch=-3"));
}

#[test]
fn delay_flushes_before_next_pass_and_accepts_stop() {
    let root = fixture("");
    let dir = root.path();
    let mut child = fx(dir, &["run", "-", "--delay-ms", "650", "-o", "auto"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"input source.fx\npass one\ncheck\npass two\nframe\n")
        .unwrap();
    let mut line = String::new();
    let mut pipe = BufReader::new(child.stdout.take().unwrap());
    pipe.read_line(&mut line).unwrap();
    let arrived = Instant::now();
    let result: Value = serde_json::from_str(&line).unwrap();
    artifacts(&result);
    assert_eq!(result["pass"], "one");
    assert!(child.try_wait().unwrap().is_none());
    assert!(!dir.join("auto/002-two").exists());
    assert!(fail(dir, &["resume", "auto"]).contains("already running"));
    assert_eq!(ok(dir, &["stop", "auto"])["state"], "stopping");
    assert!(child.wait().unwrap().success());
    assert_eq!(ok(dir, &["status", "auto"])["state"], "paused");
    assert!(!dir.join("auto/002-two").exists());
    let resumed = parse_output(fx(dir, &["resume", "auto"]).output().unwrap());
    assert_eq!(resumed.last().unwrap()["state"], "done");
    assert!(arrived.elapsed() >= Duration::from_millis(600));
}

#[test]
fn auto_batch_uses_native_bundles_and_keeps_overrides_temporary() {
    let root = fixture(
        "pass mix\nset tap.pitch=-4\naudio -o take.wav\npass review\ninspect --size 180x120\npass export\nsequence --size 64x48 --wav -s scene.fps=10\natlas --size 32x24 --columns 4\n",
    );
    let rows = parse_output(
        fx(root.path(), &["run", "job.plan", "-o", "out"])
            .output()
            .unwrap(),
    );
    assert_eq!(rows.len(), 3);
    for row in &rows {
        artifacts(row);
    }
    let dir = path(&rows[2]["dir"]);
    let bundle = |name: &str| -> Value {
        serde_json::from_slice(&fs::read(dir.join(name).join("manifest.json")).unwrap()).unwrap()
    };
    assert_eq!(bundle("001-sequence/frames")["frame_count"], 4);
    assert_eq!(bundle("002-atlas/atlas")["frame_count"], 8);
    assert!(dir.join("001-sequence/frames/mix.wav").is_file());
    assert!(dir.join("002-atlas/atlas/atlas.png").is_file());
}

#[test]
fn kill_mid_movie_keeps_committed_frames_and_recovers_bit_for_bit() {
    let root = fixture(
        "pass draft\nframe -a hit --size 144x96\npass film\nset tap.pitch=-5\nrender --samples 2 -o cut.avi\npass sound\naudio\n",
    );
    let dir = root.path();
    let source = SOURCE
        .replace("400ms fps=20", "1s fps=40")
        .replace("96x64", "288x192")
        .replace("130ms", "890ms");
    fs::write(dir.join("source.fx"), &source).unwrap();
    let first = ok(dir, &["run", "job.plan", "-o", "cut", "--manual"]);
    let proof = fs::read(path(&first["preview"])).unwrap();
    let mut child = fx(dir, &["approve", "cut", "draft", "-s", "glint.power=~"])
        .spawn()
        .unwrap();
    let spool = dir.join("cut/002-film/frames-002");
    wait_file(&mut child, &spool.join("00004.crc"));
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success());
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(9));
    }

    let partial = ok(dir, &["status", "cut"]);
    assert_eq!(partial["state"], "paused");
    assert_eq!(partial["command"], "render");
    assert_eq!(partial["completed_steps"], 1);
    let completed = partial["frames"].as_u64().unwrap();
    assert!((4..40).contains(&completed), "{partial}");
    assert_eq!(partial["total"], 40);
    assert!(!dir.join("cut/002-film/002-render/cut.avi").exists());
    fail(dir, &["approve", "cut", "draft"]);
    let first_frame = spool.join("00000.png");
    let stamp = first_frame.metadata().unwrap();
    let bytes = fs::read(&first_frame).unwrap();
    // One damaged checkpoint plus an incomplete later PNG. Only those may be redrawn.
    fs::write(spool.join("00001.png"), b"torn").unwrap();
    fs::write(spool.join("00039.png"), b"partial").unwrap();
    fs::write(dir.join("cut/002-film/.pending/cut.avi"), b"partial").unwrap();
    fs::write(dir.join("source.fx"), "scene unrelated").unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let film = ok(
        elsewhere.path(),
        &["resume", dir.join("cut").to_str().unwrap()],
    );
    artifacts(&film);
    assert_eq!(film["pass"], "film");
    assert_eq!(film["state"], "waiting");
    assert_eq!(ok(dir, &["resume", "cut"]), film);
    assert_eq!(fs::read(path(&first["preview"])).unwrap(), proof);
    assert_eq!(fs::read(&first_frame).unwrap(), bytes);
    assert_eq!(
        first_frame.metadata().unwrap().modified().unwrap(),
        stamp.modified().unwrap()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(first_frame.metadata().unwrap().ino(), stamp.ino());
    }
    assert!(!dir.join("cut/003-sound").exists());
    fs::write(dir.join("source.fx"), source).unwrap();
    ok(dir, &["run", "job.plan", "-o", "clean", "--manual"]);
    ok(dir, &["approve", "clean", "draft", "-s", "glint.power=~"]);
    ok(
        dir,
        &[
            "render",
            "source.fx",
            "-s",
            "glint.power=~",
            "-s",
            "tap.pitch=-5",
            "--samples",
            "2",
            "-o",
            "direct.avi",
        ],
    );
    let movie = fs::read(dir.join("cut/002-film/002-render/cut.avi")).unwrap();
    assert!(movie.starts_with(b"RIFF"));
    assert!(movie.windows(4).any(|w| w == b"MJPG"));
    assert!(movie.windows(4).any(|w| w == b"auds"));
    assert!(movie == fs::read(dir.join("clean/002-film/002-render/cut.avi")).unwrap());
    assert!(movie == fs::read(dir.join("direct.avi")).unwrap());
    for i in 0..40 {
        let name = format!("{i:05}.png");
        assert!(
            fs::read(spool.join(&name)).unwrap()
                == fs::read(dir.join("clean/002-film/frames-002").join(name)).unwrap()
        );
    }
    eprintln!(
        "Killed after {completed}/40 frames. All 40 PNGs and {} AVI bytes match clean and direct exports",
        movie.len()
    );
    assert_eq!(ok(dir, &["approve", "cut", "film"])["pass"], "sound");
}

#[test]
fn retry_does_not_replace_earlier_work_or_require_a_second_consent() {
    let root = fixture("pass cut\nframe\npass film\ncheck\nrender\n");
    let dir = root.path();
    let first = ok(dir, &["run", "job.plan", "-o", "out", "--manual"]);
    let guard = dir.join("out/002-film/frames-002");
    fs::create_dir(guard.parent().unwrap()).unwrap();
    fs::write(&guard, b"existing file").unwrap();
    assert!(fail(dir, &["approve", "out", "cut", "-s", "glint.power=~"]).contains("Retry"));
    let status = ok(dir, &["status", "out"]);
    assert_eq!(status["state"], "failed");
    assert_eq!(status["completed_steps"], 1);
    assert_eq!(fs::read(&guard).unwrap(), b"existing file");
    fail(dir, &["approve", "out", "cut"]);
    let checked = dir.join("out/002-film/001-check/result.json");
    let stamp = checked.metadata().unwrap().modified().unwrap();
    let cursor = dir.join("out/state.json");
    let before = fs::read(&cursor).unwrap();
    fs::remove_file(guard).unwrap();
    let film = ok(dir, &["resume", "out"]);
    assert_eq!(film["pass"], "film");
    assert_eq!(checked.metadata().unwrap().modified().unwrap(), stamp);
    assert!(
        !fs::read_to_string(path(&film["dir"]).join("002-render/scene.fx"))
            .unwrap()
            .contains("power=")
    );
    // Model loss between publishing a complete directory and saving its cursor.
    // Resume must adopt the verified result. No frame cache is needed to do so.
    fs::remove_dir_all(dir.join("out/002-film/frames-002")).unwrap();
    let movie = path(&film["dir"]).join("002-render/movie.avi");
    let finished = movie.metadata().unwrap().modified().unwrap();
    fs::write(&cursor, before).unwrap();
    assert_eq!(ok(dir, &["resume", "out"]), film);
    assert_eq!(movie.metadata().unwrap().modified().unwrap(), finished);
    assert!(!dir.join("out/002-film/frames-002").exists());
    fs::remove_file(path(&first["preview"])).unwrap();
    assert!(fail(dir, &["approve", "out", "film"]).contains("artifact"));
    assert_eq!(ok(dir, &["status", "out"])["state"], "waiting");
}

#[test]
fn copied_assets_are_rebased_and_damage_blocks_approval() {
    let root = fixture("pass draft\nframe\npass final\nframe\naudio\n");
    let dir = root.path();
    let source = "scene Shot size=96x64 dur=200ms\nlet tex 'image 1.png'\nsprite tile path=$tex\nsfx cue sample path=sample.wav dur=100ms\n";
    fs::write(dir.join("source.fx"), source).unwrap();
    assert!(fail(dir, &["run", "job.plan", "-o", "out"]).contains("image 1.png"));
    strike_media::png(&dir.join("image 1.png"), 1, 1, &[233, 144, 222, 255]).unwrap();
    strike_media::wav(&dir.join("sample.wav"), &[[0.2, -0.2]; 4800]).unwrap();
    let first = ok(dir, &["run", "job.plan", "-o", "out", "--manual"]);
    fs::remove_file(dir.join("image 1.png")).unwrap();
    fs::write(dir.join("sample.wav"), "damaged original").unwrap();
    fail(dir, &["approve", "out", "draft", "-s", "tile.path=new.png"]);
    let copy = dir.join("out/assets/0000.png");
    let bytes = fs::read(&copy).unwrap();
    fs::write(&copy, b"truncated").unwrap();
    assert!(fail(dir, &["approve", "out", "draft"]).contains("image 1.png"));
    fs::write(copy, bytes).unwrap();
    let last = ok(dir, &["approve", "out", "draft"]);
    assert_eq!(
        fs::read(path(&first["preview"])).unwrap(),
        fs::read(path(&last["preview"])).unwrap()
    );
    assert!(path(&last["dir"]).join("002-audio/mix.wav").is_file());
}

#[test]
fn no_shell_or_output_path_escape_and_no_implicit_overwrites() {
    let root = fixture("");
    let dir = root.path();
    for op in [
        "quit",
        "exec echo",
        "frame --out=../../a.png",
        "frame -o ../../a.png",
        "audio --stems /tmp/x",
        "render -o ../loss.avi",
        "inspect -o receipt.json",
        "check\npass here\ncheck",
        "set glint.power=-1",
    ] {
        fs::write(
            dir.join("job.plan"),
            format!("input source.fx\npass here\n{op}\n"),
        )
        .unwrap();
        fail(dir, &["run", "job.plan", "-o", "out"]);
        assert!(!dir.join("out").exists());
    }
    fs::write(dir.join("job.plan"), "input source.fx\npass valid\ncheck\n").unwrap();
    fs::create_dir(dir.join("out")).unwrap();
    fail(dir, &["run", "job.plan", "-o", "out"]);
    assert_eq!(fs::read_to_string(dir.join("source.fx")).unwrap(), SOURCE);
}

#[test]
fn broken_pipe_cannot_consent_and_modified_snapshots_fail_closed() {
    let root = fixture("pass first\nframe\npass second\ncheck\n");
    let dir = root.path();
    let mut run = fx(dir, &["run", "-", "-o", "work", "--manual"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Close the receiver before supplying the plan, eliminating any timing race.
    drop(run.stdout.take());
    run.stdin
        .take()
        .unwrap()
        .write_all(&fs::read(dir.join("job.plan")).unwrap())
        .unwrap();
    assert!(!run.wait().unwrap().success());
    let gate = ok(dir, &["resume", "work"]);
    assert_eq!(gate["state"], "waiting");
    assert_eq!(gate["pass"], "first");
    for name in ["plan.txt", "input.fx", "state.json", "snapshot.json"] {
        let file = dir.join("work").join(name);
        let original = fs::read(&file).unwrap();
        fs::write(&file, b"{").unwrap();
        fail(dir, &["approve", "work", "first"]);
        assert!(!dir.join("work/002-second").exists());
        fs::write(file, original).unwrap();
        assert_eq!(ok(dir, &["status", "work"]), gate);
    }
}

#[test]
fn stop_during_render_yields_a_resumable_checkpoint() {
    let root = fixture("pass reel\nrender --size 240x160\n");
    let dir = root.path();
    fs::write(dir.join("source.fx"), SOURCE.replace("fps=20", "fps=120")).unwrap();
    let mut child = fx(dir, &["run", "job.plan", "-o", "work"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let spool = dir.join("work/001-reel/frames-001");
    wait_file(&mut child, &spool.join("00001.crc"));
    assert_eq!(ok(dir, &["stop", "work"])["state"], "stopping");
    let pause = parse_output(child.wait_with_output().unwrap())
        .pop()
        .unwrap();
    assert_eq!(pause["state"], "paused");
    assert!((1..48).contains(&pause["frames"].as_u64().unwrap()));
    let stamp = spool
        .join("00000.png")
        .metadata()
        .unwrap()
        .modified()
        .unwrap();
    let done = ok(dir, &["resume", "work"]);
    assert_eq!(done["state"], "done");
    assert_eq!(
        stamp,
        spool
            .join("00000.png")
            .metadata()
            .unwrap()
            .modified()
            .unwrap()
    );
}

#[test]
fn approvals_preflight_downstream_outputs_without_changing_the_gate() {
    let root = fixture("pass draft\nframe\npass export\nrender\natlas --columns 1 --size 256x256\n");
    let dir = root.path();
    let first = ok(dir, &["run", "job.plan", "-o", "out", "--manual"]);
    let state = dir.join("out/state.json");
    let before = fs::read(&state).unwrap();
    for edit in ["scene.bg=clear", "scene.fps=120"] {
        fail(dir, &["approve", "out", "draft", "-s", edit]);
        assert_eq!(fs::read(&state).unwrap(), before);
        assert_eq!(ok(dir, &["resume", "out"]), first);
    }
    assert!(!dir.join("out/002-export").exists());
    assert_eq!(ok(dir, &["approve", "out", "draft"])["state"], "waiting");

    for command in ["atlas --columns 0", "sequence --samples 17", "render --wav"] {
        fs::write(dir.join("bad.plan"), format!("input source.fx\npass draft\nframe\npass deliver\n{command}\n")).unwrap();
        assert!(fail(dir, &["run", "bad.plan", "-o", "invalid"]).contains("line 5"));
        assert!(!dir.join("invalid").exists());
    }
}

#[test]
fn pass_index_points_to_the_persistent_scene_and_requested_review() {
    let root = fixture("pass draft\nframe -s glint.power=.5\npass game\nset tap.pitch=-2\ninspect --size 120x80 -o check\natlas --padding 3 --wav -o game -s scene.size=64x48 -s scene.fps=10\npass alt\nsequence -s scene.fps=10 --transparent\n");
    let dir = root.path();
    let first = ok(dir, &["run", "job.plan", "-o", "out", "--manual"]);
    let base = fs::read_to_string(path(&first["scene"])).unwrap();
    assert_eq!(base, SOURCE);
    let game = ok(dir, &["approve", "out", "draft", "-s", "hit.at=125ms"]);
    let folder = path(&game["dir"]);
    assert_eq!(path(&game["preview"]), folder.join("002-inspect/check/sheet.png"));
    assert!(!folder.join("004-sheet").exists());
    for k in ["mix", "review", "manifest"] {
        assert!(folder.join(path(&game[k])).is_file(), "{k}: {game}");
    }
    assert_eq!(game["mix"], serde_json::json!(Path::new("003-atlas/game/mix.wav")));
    assert!(game["peak_db"].is_number());
    assert_eq!(ok(dir, &["resume", "out"]), game);
    let other = tempfile::tempdir().unwrap();
    let approved = path(&game["scene"]);
    let summary = ok(other.path(), &["check", approved.to_str().unwrap()]);
    assert_eq!(summary["marks"]["hit"], 0.125);
    assert_eq!(summary["fps"], 20);
    assert_eq!(summary["size"], serde_json::json!([96,64]));
    assert!(fs::read_to_string(&approved).unwrap().contains("pitch=-2"));
    ok(other.path(), &["audio", approved.to_str().unwrap(), "-o", "approved.wav"]);
    assert!(fs::read(other.path().join("approved.wav")).unwrap() == fs::read(folder.join(path(&game["mix"]))).unwrap());
    let alt = ok(dir, &["approve", "out", "game", "-s", "hit.at=150ms"]);
    let current = ok(other.path(), &["check", path(&alt["scene"]).to_str().unwrap()]);
    assert_eq!(current["fps"],20);
    assert_eq!(current["marks"]["hit"],0.15);
}

#[test]
fn killed_sprite_exports_reuse_intact_frames_and_match_direct_bundles() {
    for op in ["sequence", "atlas"] {
        let mut flags = vec!["--reverse", "--samples", "2", "--shutter", ".8", "--wav", "-s", "scene.fps=32"];
        if op == "atlas" {
            flags.extend(["-s", "scene.size=240x160", "--columns", "7", "--padding", "3"]);
        } else {
            flags.extend(["--size", "240x160", "--transparent"]);
        }
        let root = fixture(&format!("pass first\nframe -a hit\npass game\n{op} {} -o pack\npass later\nframe\n", flags.join(" ")));
        let dir = root.path();
        let source = SOURCE.replace("400ms", "1.01s").replace("130ms", "740ms");
        fs::write(dir.join("source.fx"), &source).unwrap();
        let first = ok(dir, &["run", "job.plan", "-o", "out", "--manual"]);
        let proof = fs::read(path(&first["preview"])).unwrap();
        let mut child = fx(dir, &["approve", "out", "first", "-s", "glint.power=.8"])
            .spawn().unwrap();
        let spool = dir.join("out/002-game/frames-001");
        wait_file(&mut child, &spool.join("00005.crc"));
        child.kill().unwrap();
        assert!(!child.wait().unwrap().success());
        let status = ok(dir, &["status", "out"]);
        assert_eq!(status["state"], "paused");
        assert_eq!(status["command"], op);
        assert_eq!(status["total"], 33);
        assert_eq!(path(&status["spool"]), spool.canonicalize().unwrap());
        assert!((5..33).contains(&status["frames"].as_u64().unwrap()));
        fail(dir, &["approve", "out", "first"]);
        let mut retained = Vec::new();
        for i in 0..33 {
            let file = spool.join(format!("{i:05}.png"));
            if file.with_extension("crc").exists() && !(1..=3).contains(&i) {
                retained.push((file.clone(), file.metadata().unwrap(), fs::read(&file).unwrap()));
            }
        }
        fs::write(spool.join("00001.png"),b"torn").unwrap();
        fs::remove_file(spool.join("00002.png")).unwrap();
        fs::write(spool.join("00003.crc"),b"[").unwrap();
        fs::write(dir.join("out/002-game/.pending/pack"), b"partial").unwrap();
        fs::write(dir.join("source.fx"), "scene unrelated").unwrap();
        let id = spool.join("render.json");
        let original = fs::read(&id).unwrap();
        fs::write(&id,b"[0,0,0]").unwrap();
        assert!(fail(dir, &["resume", "out"]).contains("wrong render spool"));
        fs::write(&id,original).unwrap();

        let elsewhere = tempfile::tempdir().unwrap();
        let game = ok(elsewhere.path(), &["resume", dir.join("out").to_str().unwrap()]);
        assert_eq!(game["state"], "waiting");
        assert_eq!(game["pass"],"game");
        assert_eq!(ok(dir, &["resume", "out"]), game);
        assert!(!dir.join("out/003-later").exists());
        assert_eq!(fs::read(path(&first["preview"])).unwrap(), proof);
        for (file, stamp, bytes) in &retained {
            assert!(fs::read(file).unwrap() == *bytes);
            assert_eq!(file.metadata().unwrap().modified().unwrap(), stamp.modified().unwrap());
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                assert_eq!(file.metadata().unwrap().ino(), stamp.ino());
            }
        }
        let export = path(&game["dir"]).join(format!("001-{op}"));
        let result: Value = serde_json::from_slice(&fs::read(export.join("result.json")).unwrap()).unwrap();
        assert_eq!(result["reused_frames"], retained.len());
        assert_eq!(result["repaired_frames"],3);
        let mut args = vec![op, "source.fx", "-s", "glint.power=.8", "-o", "direct"];
        args.extend(flags);
        fs::write(dir.join("source.fx"), source).unwrap();
        ok(dir, &args);
        let direct = dir.join("direct");
        let saved = export.join("pack");
        assert_eq!(fs::read_dir(&saved).unwrap().count(), fs::read_dir(&direct).unwrap().count());
        for entry in fs::read_dir(direct).unwrap() {
            let entry = entry.unwrap();
            assert!(fs::read(entry.path()).unwrap() == fs::read(saved.join(entry.file_name())).unwrap(), "mismatch: {}",entry.path().display());
        }
        eprintln!("{op} retained {} intact PNGs and repaired 3. All 33 frames, manifest and WAV match direct output.",retained.len());
    }
}
