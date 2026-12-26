//! End-to-end checks of the ordinary job, its EXR checkpoints and batch gates.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = "scene test size=83x57 dur=1s fps=50
mark hit 6f
flash spark at=hit dur=725ms power=2.35
";

fn setup(plan: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("shot.fx"), SOURCE).unwrap();
    fs::write(d.path().join("job.plan"), format!("input shot.fx\n{plan}")).unwrap();
    d
}

fn fx(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_fx"));
    cmd.current_dir(dir)
        .env("PATH", "/missing")
        .env("RAYON_NUM_THREADS", "2")
        .args(args);
    cmd
}

fn invoke(dir: &Path, args: &[&str], success: bool) -> Value {
    let out = fx(dir, args).output().unwrap();
    assert_eq!(out.status.success(), success, "{args:?}: {out:?}");
    serde_json::from_slice(if success { &out.stdout } else { &out.stderr }).unwrap()
}

fn ok(dir: &Path, args: &[&str]) -> Value {
    invoke(dir, args, true)
}

fn path(v: &Value) -> PathBuf {
    PathBuf::from(v.as_str().unwrap())
}

fn read(file: &Path) -> Value {
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}

fn identical(a: &Path, b: &Path) {
    for entry in fs::read_dir(a).unwrap() {
        let p = entry.unwrap().path();
        let q = b.join(p.file_name().unwrap());
        if p.is_dir() {
            identical(&p, &q);
        } else {
            assert!(
                fs::read(&p).unwrap() == fs::read(&q).unwrap(),
                "{p:?} and {q:?} differ"
            );
        }
    }
    assert_eq!(
        fs::read_dir(a).unwrap().count(),
        fs::read_dir(b).unwrap().count()
    );
}

#[test]
fn selections_checked_before_creation_and_consent() {
    for flags in [
        "--frames 3..50",
        "--frames 7..5",
        "--frames 1..2 --all-frames",
        "-a hit --frames 1..",
        "--all-frames -a hit",
        "-a hit+50f",
        "-a end,end,0f..800f",
        "--wav",
        "-o ../escaped",
        &format!("-o {}", "x".repeat(256)),
        "--shutter 1.1",
        "--samples 17",
        "--transparent -s scene.bg=black",
    ] {
        let d = setup(&format!("pass proof\nframe\npass final\nlayers {flags}"));
        let error = invoke(
            d.path(),
            &["run", "job.plan", "--manual", "-o", "job"],
            false,
        );
        assert!(
            error["error"].as_str().unwrap().contains("plan line 5"),
            "{error}"
        );
        assert!(!d.path().join("job").exists());
    }

    let temp = setup("pass proof\nframe\npass hdr\nlayers -a hit+9f\nlayers --frames 11..49");
    let d = temp.path();
    let first = ok(d, &["run", "job.plan", "--manual", "-o", "review"]);
    let state = d.join("review/state.json");
    let saved = fs::read(&state).unwrap();
    for (edit, flag) in [("scene.dur=900ms", "--frames"), ("hit.at=900ms", "--at")] {
        let failure = invoke(d, &["approve", "review", "proof", "-s", edit], false);
        assert!(
            failure["error"].as_str().unwrap().contains(flag),
            "{failure}"
        );
        assert_eq!(fs::read(&state).unwrap(), saved);
        assert_eq!(ok(d, &["status", "review"]), first);
        assert!(!d.join("review/002-hdr").exists());
    }
}

#[test]
fn automatic_picks_and_plate_sequence_use_native_products_and_receipts() {
    let temp = setup(
        "pass finish\nlayers --transparent\nlayers --transparent -a hit,7f..9f,end -s spark.power=4 --reverse\nlayers --transparent --all-frames -o 'hdr set'",
    );
    let d = temp.path();
    strike_media::png(&d.join("back.png"), 32, 24, &vec![90; 32 * 24 * 4]).unwrap();
    fs::write(
        d.join("shot.fx"),
        format!("{SOURCE}plate back path=back.png\n"),
    )
    .unwrap();
    fs::write(d.join("opaque.plan"), "input shot.fx\npass proof\nlayers").unwrap();
    let err = invoke(d, &["run", "opaque.plan", "-o", "bad"], false);
    assert!(err["error"].as_str().unwrap().contains("--transparent"));
    assert!(!d.join("bad").exists());

    let row = ok(d, &["run", "job.plan", "-o", "job"]);
    assert_eq!(row["state"], "done");
    let pass = path(&row["dir"]);
    assert_eq!(
        path(&row["manifest"]),
        Path::new("003-layers")
            .join("hdr set")
            .join("manifest.json")
    );
    assert!(
        fs::read(path(&row["preview"]))
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    for (i, options) in [
        "",
        "-a hit,7f..9f,end -s spark.power=4 --reverse",
        "--all-frames",
    ]
    .iter()
    .enumerate()
    {
        let name = format!("reference-{i}");
        let mut args = vec!["layers", "shot.fx", "--transparent", "-o", &name];
        args.extend(options.split_whitespace());
        let direct = ok(d, &args);
        let command = pass.join(format!("{:03}-layers", i + 1));
        let result = read(&command.join("result.json"));
        assert_eq!(result["frames"], direct["frames"]);
        assert_eq!(result["reused_frames"], 0);
        let target = command.join(path(&result["out"]));
        identical(&d.join(name), &target);
        let receipt = read(&command.join("receipt.json"));
        for (file, hash) in receipt["files"].as_object().unwrap() {
            assert_eq!(
                *hash,
                crc32fast::hash(&fs::read(command.join(file)).unwrap())
            );
        }
    }
    assert_eq!(ok(d, &["resume", "job"]), row);
    fs::write(pass.join("003-layers/hdr set/beauty/00000.exr"), b"damaged").unwrap();
    let err = invoke(d, &["resume", "job"], false);
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .contains("committed artifact")
    );
}

#[test]
fn killed_range_moves_repairs_whole_triplets_and_preserves_other_work() {
    let temp = setup(
        "pass review\nframe\npass hdr\nlayers --frames 5..45 --size 185x123 --samples 2\npass finish\nframe",
    );
    let d = temp.path();
    ok(
        d,
        &[
            "layers",
            "shot.fx",
            "--frames",
            "5..45",
            "--size",
            "185x123",
            "--samples",
            "2",
            "-o",
            "reference",
        ],
    );
    let first = ok(d, &["run", "job.plan", "--manual", "-o", "job"]);
    let proof = fs::read(path(&first["preview"])).unwrap();
    let mut child = fx(d, &["approve", "job", "review"]).spawn().unwrap();
    let spool = d.join("job/002-hdr/frames-001");
    let deadline = Instant::now() + Duration::from_secs(45);
    while !spool.join("00007.crc").is_file() {
        assert!(child.try_wait().unwrap().is_none() && Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    }
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success());
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(9));
    }
    let paused = ok(d, &["status", "job"]);
    assert_eq!(paused["state"], "paused");
    assert_eq!(paused["command"], "layers");
    assert_eq!(paused["total"], 41);
    let count = paused["frames"].as_u64().unwrap();
    assert!((8..41).contains(&count));
    assert!(!d.join("job/002-hdr/001-layers").exists());
    // Missing base, damaged bloom, swapped marker and altered peak. A file
    // without a valid marker cannot stand in for the other two planes.
    fs::remove_file(spool.join("00001.base.exr")).unwrap();
    fs::write(spool.join("00002.bloom.exr"), b"damaged").unwrap();
    fs::copy(spool.join("00000.crc"), spool.join("00003.crc")).unwrap();
    let marker = spool.join("00004.crc");
    let mut record = read(&marker);
    record[0]["peak_bits"] = 1.into();
    fs::write(marker, record.to_string()).unwrap();
    let keep = ["00000.base.exr", "00005.bloom.exr", "00007.beauty.exr"];
    let saved = keep.map(|name| fs::metadata(spool.join(name)).unwrap());
    fs::rename(d.join("job"), d.join("moved")).unwrap();
    fs::remove_file(d.join("shot.fx")).unwrap();
    fs::remove_file(d.join("job.plan")).unwrap();
    let row = ok(d, &["resume", "moved"]);
    assert_eq!(row["state"], "waiting");
    assert_eq!(row["pass"], "hdr");
    assert_eq!(row["next"], "finish");
    assert!(!d.join("moved/003-finish").exists());
    assert_eq!(
        fs::read(d.join("moved/001-review/001-frame/frame.png")).unwrap(),
        proof
    );
    let pass = path(&row["dir"]);
    let command = pass.join("001-layers");
    let result = read(&command.join("result.json"));
    assert_eq!(result["reused_frames"], count - 4);
    assert_eq!(result["repaired_frames"], 4);
    identical(&d.join("reference"), &command.join("layers"));
    for (name, before) in keep.iter().zip(saved) {
        let after = fs::metadata(pass.join("frames-001").join(name)).unwrap();
        assert_eq!(before.modified().unwrap(), after.modified().unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(before.ino(), after.ino());
        }
    }
    assert_eq!(ok(d, &["resume", "moved"]), row);
    assert_eq!(ok(d, &["approve", "moved", "hdr"])["pass"], "finish");
    assert_eq!(ok(d, &["approve", "moved", "finish"])["state"], "done");
}

#[test]
fn batch_expands_times_and_preflights_all_selected_jobs() {
    let temp = setup("");
    let d = temp.path();
    let text = "shot a shot.fx at=hit+2f\nshot b shot.fx at=hit+4f\nshot c shot.fx\npass proof\nframe -a {at}\nlayers -a {at}\npass take\nlayers --frames 5..12 --transparent";
    fs::write(d.join("set.batch"), text).unwrap();
    let first = ok(
        d,
        &[
            "batch",
            "run",
            "set.batch",
            "-o",
            "set",
            "--manual",
            "--jobs",
            "3",
        ],
    );
    let report = read(&path(&first["report"]));
    for (row, time) in report["shots"]
        .as_array()
        .unwrap()
        .iter()
        .zip([0.16, 0.20, 0.12])
    {
        let manifest = d
            .join("set")
            .join(path(&row["dir"]))
            .join(path(&row["manifest"]));
        assert_eq!(read(&manifest)["frames"][0]["time_s"], time);
    }
    let err = invoke(
        d,
        &[
            "batch",
            "approve",
            "set",
            "proof",
            "--only",
            "a,b",
            "-s",
            "b:scene.dur=200ms",
        ],
        false,
    );
    assert!(err["error"].as_str().unwrap().contains("--frames"), "{err}");
    for shot in ["a", "b", "c"] {
        assert_eq!(
            ok(d, &["status", &format!("set/shots/{shot}")])["pass"],
            "proof"
        );
    }
    let approved = ok(
        d,
        &[
            "batch",
            "approve",
            "set",
            "proof",
            "--only",
            "a,b",
            "-s",
            "b:spark.power=3",
        ],
    );
    assert_eq!(approved["completed"], 2);
    assert_eq!(ok(d, &["batch", "approve", "set", "take"])["state"], "done");
    let omitted = ok(d, &["status", "set/shots/c"]);
    assert_eq!(omitted["pass"], "proof");
    assert_eq!(omitted["state"], "waiting");
    assert!(!d.join("set/shots/c/002-take").exists());
}
