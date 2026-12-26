//! Real CLI, saved jobs and packed PCM. No audio device or encoder needed.
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

fn fx(root: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_fx"))
        .args(args)
        .current_dir(root)
        .env("RAYON_NUM_THREADS", "2")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty() && output.stdout.len() < 2048);
    serde_json::from_slice(&output.stdout).unwrap()
}

fn fail(output: Output) -> String {
    assert!(!output.status.success() && output.stdout.is_empty());
    let v: Value = serde_json::from_slice(&output.stderr).unwrap();
    v["error"].as_str().unwrap().to_owned()
}

fn path(value: &Value) -> PathBuf {
    value.as_str().unwrap().into()
}
fn read(file: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, u32> {
    let mut tree = BTreeMap::new();
    for item in fs::read_dir(dir).unwrap() {
        let p = item.unwrap().path();
        if p.is_dir() {
            tree.extend(snapshot(&p));
        } else {
            tree.insert(p.clone(), crc32fast::hash(&fs::read(&p).unwrap()));
        }
    }
    tree
}

fn run(root: &Path, input: &[u8]) -> Value {
    ok(fx(
        root,
        &["batch", "run", "-", "-o", "job", "--manual"],
        input,
    ))
}

fn listen(root: &Path, job: &str, out: &str) -> Output {
    fx(root, &["batch", "audition", job, "-o", out], &[])
}

// Compare each range against the real master from the report, not the
// exporter's own source pointer. Include both ends of every silent gap.
fn verify(output: &Value, status: &Value) -> Vec<Vec<u8>> {
    let index = read(path(&output["index"]));
    let report = path(&status["report"]);
    let rows = read(&report);
    let shots = rows["shots"].as_array().unwrap();
    assert_eq!(path(&index["report"]), report);
    assert_eq!(index["pass"], status["pass"]);
    assert_eq!(index["pass"], output["pass"]);
    assert_eq!(index["channels"], 2);
    assert_eq!(index["bits_per_sample"], 24);
    assert_eq!(index["sample_rate"], 48000);
    assert_eq!(index["gap_frames"], 9600);
    assert_eq!(index["frames"], output["frames"]);
    assert_eq!(output["clips"], shots.len());
    let clips = index["clips"].as_array().unwrap();
    assert_eq!(clips.len(), shots.len());
    let joined = fs::read(path(&output["wav"])).unwrap();
    assert_eq!(&joined[..4], b"RIFF");
    assert_eq!(&joined[4..8], &((joined.len() - 8) as u32).to_le_bytes());
    assert_eq!(&joined[40..44], &((joined.len() - 44) as u32).to_le_bytes());
    let mut cursor = 0;
    let mut sources = vec![];
    for (i, (shot, clip)) in shots.iter().zip(clips).enumerate() {
        let relative = path(&shot["dir"]).join(path(&shot["mix"]));
        let source = report.parent().unwrap().join(&relative);
        let data = fs::read(source).unwrap();
        assert_eq!(path(&clip["source"]), relative);
        assert_eq!(clip["name"], shot["name"]);
        assert_eq!(clip["crc32"], crc32fast::hash(&data));
        assert_eq!(&data[8..40], &joined[8..40]);
        if i > 0 {
            assert!(
                joined[44 + cursor * 6..44 + (cursor + 9600) * 6]
                    .iter()
                    .all(|&b| b == 0)
            );
            cursor += 9600;
        }
        assert_eq!(clip["start"], cursor);
        let end = cursor + (data.len() - 44) / 6;
        assert_eq!(clip["end"], end);
        assert_eq!(&joined[44 + cursor * 6..44 + end * 6], &data[44..]);
        cursor = end;
        sources.push(data);
    }
    assert_eq!(joined.len(), 44 + cursor * 6);
    assert_eq!(output["frames"], cursor);
    assert!((output["duration_s"].as_f64().unwrap() - cursor as f64 / 48000.).abs() < 1e-9);
    sources
}

#[test]
fn twelve_sounds_one_board_then_two_edited_masters_and_stems() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let sample = fx(root, &["batch", "example", "--audio"], &[]);
    assert!(sample.status.success());
    assert_eq!(sample.stdout, include_bytes!("../examples/foley.batch"));
    let status = run(root, &sample.stdout);
    assert_eq!(status["completed"], 12);
    assert!(path(&status["preview"]).is_file());
    let before = snapshot(&root.join("job"));
    let first = ok(listen(root, "job", "all"));
    let masters = verify(&first, &status);
    for shot in read(path(&status["report"]))["shots"].as_array().unwrap() {
        let review = read(
            root.join("job")
                .join(path(&shot["dir"]))
                .join(path(&shot["review"])),
        );
        assert!(review["scene"]["marks"]["hit"].is_number());
        assert_eq!(review["flags"], serde_json::json!([]));
        let mix = &review["audio"]["mix"];
        assert_eq!(mix["limited_frames"], 0);
        assert_eq!(mix["pre_limit_clipped_frames"], 0);
        assert!(mix["peak_db"].as_f64().unwrap() < -1.);
    }
    let invalid = fx(
        root,
        &[
            "batch",
            "approve",
            "job",
            "proof",
            "--only",
            "lock",
            "-s",
            "lock:pin.pan=3",
        ],
        &[],
    );
    fail(invalid);
    assert_eq!(snapshot(&root.join("job")), before);
    let next = ok(fx(
        root,
        &[
            "batch",
            "approve",
            "job",
            "proof",
            "--only",
            "lock,shield",
            "-s",
            "shield:arc.pitch=-4",
            "-s",
            "lock:pin.pan=.28",
        ],
        &[],
    ));
    assert_eq!(next["completed"], 2);
    let second = ok(listen(root, "job", "edits"));
    let edited = verify(&second, &next);
    let idx = read(path(&second["index"]));
    for (i, (name, cue, original)) in [("shield", "arc", 2), ("lock", "pin", 7)]
        .iter()
        .enumerate()
    {
        assert_eq!(idx["clips"][i]["name"], *name);
        assert!(
            root.join(format!(
                "job/shots/{name}/002-finish/001-audio/layers/{cue}.wav"
            ))
            .is_file()
        );
        assert!(edited[i] != masters[*original]);
    }
    let done = ok(fx(root, &["batch", "approve", "job", "finish"], &[]));
    assert_eq!(done["state"], "done");
    let accepted = ok(listen(root, "job", "accepted"));
    assert!(verify(&accepted, &done) == edited);
    assert!(verify(&first, &status) == masters);
}

#[test]
fn moved_batch_local_sample_independent_masters_and_intentional_silence() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let sample = "scene Take dur=277ms\nsfx grit debris dur=176ms gain_db=-8\n";
    ok(fx(
        root,
        &["audio", "-", "-o", "source clip.wav"],
        sample.as_bytes(),
    ));
    let scene = "scene Original dur=331ms\nsfx tap sample path=\"source clip.wav\" at=17ms dur=224ms pan=.48\n";
    fs::write(root.join("local shot.fx"), scene).unwrap();
    let quiet = "scene Hush dur=177ms\nsfx rest wind dur=148ms mute=true\n";
    let zap = "scene Quick dur=408ms\nsfx spark zap at=32ms dur=274ms gain_db=-5\n";
    let batch = format!(
        "shot z \"local shot.fx\"\nshot quiet\n{quiet}shot a\n{zap}pass p\naudio -o \"take 1.wav\"\n"
    );
    for (file, text) in [("one.wav", scene), ("two.wav", quiet), ("three.wav", zap)] {
        ok(fx(root, &["audio", "-", "-o", file], text.as_bytes()));
    }
    run(root, batch.as_bytes());
    fs::rename(root.join("job"), root.join("moved job")).unwrap();
    fs::remove_file(root.join("source clip.wav")).unwrap();
    fs::write(root.join("local shot.fx"), "invalid").unwrap();
    let status = ok(fx(root, &["batch", "status", "moved job"], &[]));
    let before = snapshot(&root.join("moved job"));
    let result = ok(listen(root, "moved job", "one file"));
    let masters = verify(&result, &status);
    for (i, name) in ["one.wav", "two.wav", "three.wav"].iter().enumerate() {
        assert!(masters[i] == fs::read(root.join(name)).unwrap());
    }
    assert!(masters[1][44..].iter().all(|&b| b == 0));
    let published = snapshot(&root.join("one file"));
    assert!(fail(listen(root, "moved job", "one file")).contains("fresh"));
    assert_eq!(snapshot(&root.join("one file")), published);
    assert!(fail(listen(root, "moved job", "moved job/inside")).contains("outside"));
    fail(listen(root, "moved job", "moved job/missing/sub"));
    assert!(!root.join("moved job/missing").exists());
    assert_eq!(snapshot(&root.join("moved job")), before);
}

const SHORT: &[u8]=b"shot keep\nscene First dur=165ms\nsfx tap crack dur=80ms\nshot last\nscene Last dur=183ms\nsfx tick metal dur=85ms\npass p\naudio\n";

#[test]
fn corrupt_or_stale_evidence_never_publishes_partial_audio() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let status = run(root, SHORT);
    let job = root.join("job");
    let before = snapshot(&job);
    let last = job.join("shots/last/001-p");
    let mix = last.join("001-audio/mix.wav");
    let bad = || {
        let message = fail(listen(root, "job", "bad"));
        assert!(!root.join("bad").exists());
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        message
    };
    for p in [
        path(&status["report"]),
        path(&status["preview"]),
        last.join("002-inspect/receipt.json"),
        last.join("001-audio/receipt.json"),
        last.join("001-audio/mix.wav"),
    ] {
        let orig = fs::read(&p).unwrap();
        let mut changed = orig.clone();
        changed[55] ^= 1;
        fs::write(&p, &changed).unwrap();
        bad();
        fs::remove_file(&p).unwrap();
        bad();
        fs::write(&p, orig).unwrap();
    }
    let orig = fs::read(&mix).unwrap();
    let mut wrong = orig.clone();
    wrong[34] = 16;
    fs::write(&mix, wrong).unwrap();
    assert!(bad().contains("24-bit"));
    fs::write(&mix, b"RIFF").unwrap();
    assert!(bad().contains("truncated"));
    fs::File::create(&mix)
        .unwrap()
        .set_len(600 * 48000 * 6 + 50)
        .unwrap();
    assert!(bad().contains("oversized"));
    fs::write(&mix, orig).unwrap();
    for p in [job.join("lock"), job.join("shots/last/lock")] {
        let guard = fs::File::open(p).unwrap();
        guard.try_lock().unwrap();
        assert!(bad().contains("idle"));
    }
    assert_eq!(snapshot(&job), before);
    ok(fx(root, &["approve", "job/shots/last", "p"], &[]));
    assert!(bad().contains("differs"));
}

#[cfg(unix)]
#[test]
fn symlinks_instead_of_committed_files_or_directories_are_rejected() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    run(root, SHORT);
    let elsewhere = root.join("elsewhere");
    for rel in [
        "shots/last/001-p/001-audio/mix.wav",
        "shots/last/001-p/001-audio",
        "shots/last/001-p",
        "shots/last",
        "shots",
        "001-p.json",
    ] {
        let location = root.join("job").join(rel);
        fs::rename(&location, &elsewhere).unwrap();
        symlink(&elsewhere, &location).unwrap();
        fail(listen(root, "job", "bad"));
        assert!(!root.join("bad").exists());
        fs::remove_file(&location).unwrap();
        fs::rename(&elsewhere, &location).unwrap();
    }
    symlink(root.join("job"), root.join("alias")).unwrap();
    assert!(fail(listen(root, "job", "alias/danger")).contains("outside"));
    assert!(!root.join("job/danger").exists());
    symlink(root.join("missing"), root.join("broken")).unwrap();
    assert!(fail(listen(root, "job", "broken")).contains("fresh"));
}

#[test]
fn missing_mixes_name_the_affected_shots_and_explain_the_next_pass() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    run(root, b"shot audible\nscene First dur=128ms\nsfx snap crack dur=56ms\nshot still\nscene Quiet dur=128ms\npass picture\nframe --size 48x32 --transparent\npass mixed\ninspect --size 48x32 --transparent\n");
    let msg = fail(listen(root, "job", "picture"));
    assert!(msg.contains("audible, still") && msg.contains("audio") && msg.contains("inspect"));
    ok(fx(root, &["batch", "approve", "job", "picture"], &[]));
    let msg = fail(listen(root, "job", "mixed"));
    assert!(msg.contains("still") && !msg.contains("audible"), "{msg}");
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}
