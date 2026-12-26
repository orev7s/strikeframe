//! Verify the public CLI and JSON contracts without a checkout or helper programs.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::tempdir;

fn fx(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_fx"));
    command
        .current_dir(dir)
        .args(args)
        .env("PATH", "")
        .env_remove("FX_FFMPEG");
    command
}

fn run(dir: &Path, args: &[&str]) -> Value {
    let out = fx(dir, args).output().unwrap();
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn reject(dir: &Path, args: &[&str]) -> String {
    let out = fx(dir, args).output().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{args:?}");
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(error["error"].is_string());
    error.to_string()
}

#[test]
fn compact_help_and_grouped_queries_agree_with_single_lookups() {
    let root = tempdir().unwrap();
    let d = root.path();
    let help = fx(d, &["help"]).output().unwrap().stdout;
    assert_eq!(help, fx(d, &[]).output().unwrap().stdout);
    let text = String::from_utf8(help).unwrap();
    assert!(text.contains("fx check") && text.contains("--show") && text.contains("fx spec"));
    assert!(text.contains("--manual") && text.contains("fx resume") && text.len() < 2000);
    run(d, &["new", "strike", "-o", "shot.fx"]);
    let index = run(d, &["check", "shot.fx", "--ids", "--audio"]);
    assert_eq!(index["checked"], "scene+audio");
    assert_eq!(index["ids"]["knock"], "sfx.impact");
    assert_eq!(index["ids"]["blade"], "slash");
    assert_eq!(index["warnings"], json!([]));
    let group = run(
        d,
        &[
            "spec",
            "scene.fps",
            "slash.width,sfx.impact.gain_db",
            "math",
        ],
    );
    assert_eq!(group["math"], run(d, &["spec", "expressions"]));
    assert_eq!(
        group["slash.width"],
        run(d, &["spec", "slash.width"])["slash.width"]
    );
    assert!(group["slash.width"].as_str().unwrap().contains("0.42"));
    assert_eq!(
        group["sfx.impact.gain_db"],
        run(d, &["spec", "sfx.gain_db"])["sfx.gain_db"]
    );
    let rows = run(
        d,
        &[
            "check",
            "shot.fx",
            "--show",
            "blade,knock.gain_db,blade.width,blade.sweep,hit.at",
        ],
    );
    assert_eq!(
        rows["blade"],
        run(d, &["check", "shot.fx", "--show", "blade"])
    );
    assert_eq!(rows["blade.width"]["value"], rows["blade"]["args"]["width"]);
    assert_eq!(rows["blade.width"]["spec"], group["slash.width"]);
    assert_eq!(rows["knock.gain_db"]["spec"], group["sfx.impact.gain_db"]);
    assert!(rows["blade.sweep"]["value"].is_null());
    assert_eq!(rows["hit.at"]["value"], "500ms");
    let tint = run(
        d,
        &[
            "check",
            "shot.fx",
            "--show",
            "blade.color",
            "-s",
            "red.value=#123",
        ],
    );
    assert_eq!(tint["blade.color"]["value"], "$red");
    assert_eq!(tint["blade.color"]["resolved"], "#123");
    let mut child = fx(d, &["session", "shot.fx"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"spec scene.fps slash.width,sfx.impact.gain_db math\nshow blade,knock.gain_db,blade.width,blade.sweep,hit.at\nset knock.gain=-5\nquit\n").unwrap();
    let session = child.wait_with_output().unwrap();
    let lines: Vec<Value> = String::from_utf8(session.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(lines[0], group);
    assert_eq!(lines[1], rows);
    assert!(lines[2]["error"].as_str().unwrap().contains("gain_db"));
    assert_eq!(lines[3]["quit"], true);
}

#[test]
fn bad_queries_and_edits_return_only_actionable_stderr_and_never_mutate_input() {
    let root = tempdir().unwrap();
    let d = root.path();
    run(d, &["new", "-o", "test.fx"]);
    let original = fs::read(d.join("test.fx")).unwrap();
    for (edit, hint) in [
        ("knock.gain=3", "sfx.gain_db"),
        ("blade.wdith=1", "slash.width"),
        ("blad.width=1", "--ids"),
    ] {
        let err = reject(d, &["patch", "test.fx", edit, "--in-place"]);
        assert!(err.len() < 180 && err.contains(hint), "{err}");
        assert!(!err.contains("gain_db_curve"));
        assert_eq!(original, fs::read(d.join("test.fx")).unwrap());
    }
    assert!(reject(d, &["spec", "slash,slash.wdth"]).contains("slash.width"));
    assert!(reject(d, &["spec", "sfx.impact.path"]).contains("sample"));
    assert!(reject(d, &["check", "test.fx", "--show", "blade,bogus"]).contains("--ids"));
    assert!(reject(d, &["check", "test.fx", "--show", "blade", "--audio"]).contains("--audio"));
}

#[test]
fn trimmed_audio_and_sound_only_comparison_use_the_real_mix() {
    let root = tempdir().unwrap();
    let d = root.path();
    fs::write(
        d.join("s.fx"),
        "scene S fps=30 size=64x48 dur=180ms\nsfx drop crack at=100ms dur=150ms",
    )
    .unwrap();
    let plain = run(d, &["check", "s.fx"]);
    assert_eq!(plain["checked"], "scene");
    assert!(plain.get("audio").is_none());
    let mix = run(d, &["check", "s.fx", "--audio"]);
    assert_eq!(mix["warnings"], json!(["audio_tail_trimmed"]));
    assert_eq!(mix["truncated"], json!(["drop"]));
    assert_eq!(fs::read_dir(d).unwrap().count(), 1);
    let inspected = run(d, &["inspect", "s.fx", "-o", "review"]);
    assert_eq!(inspected["flags"], mix["warnings"]);
    assert_eq!(inspected["truncated"], mix["truncated"]);
    assert!(inspected.get("sheet").is_none());
    for field in ["sound", "mix", "report"] {
        assert!(d.join(inspected[field].as_str().unwrap()).is_file());
    }
    let fixed = run(d, &["check", "s.fx", "--audio", "-s", "scene.dur=1s"]);
    assert_eq!(fixed["warnings"], json!([]));
    let pair = run(
        d,
        &["compare", "s.fx", "-s", "drop.gain_db=-6", "-o", "pair"],
    );
    assert_eq!(pair["samples"], 0);
    assert_eq!(pair["audio_changed"], true);
    assert_eq!(pair["rms_db_delta"], -6);
    for field in ["sheet", "before", "after"] {
        assert!(d.join(pair[field].as_str().unwrap()).is_file());
    }
    let all = run(
        d,
        &["compare", "s.fx", "-s", "drop.gain_db=-6", "--all-frames"],
    );
    assert_eq!(all["frames"], 6);
    assert_eq!(all["audio_changed"], true);
    assert_eq!(all["rgba_equal"], true);
    assert_eq!(all["changed_frames"], 0);
    assert_eq!(
        run(d, &["compare", "s.fx", "s.fx", "--all-frames"])["audio_changed"],
        false
    );
}

#[test]
fn all_frames_includes_partial_last_frame_and_compares_alpha() {
    let root = tempdir().unwrap();
    let d = root.path();
    for (duration, fps, at, frames, index) in [
        ("10ms", 24, "0", 1, 0),
        ("65f", 30, "64f", 65, 64),
        ("100.1ms", 60, "6f", 7, 6),
        ("1s", 29, "end-1f", 29, 28),
    ] {
        // RGB stays black. Only coverage changes, for exactly one exported frame.
        fs::write(d.join("a.fx"), format!("scene A fps={fps} size=64x48 dur={duration} bg=transparent bloom=0\nfield dot at={at} dur=1f expr=1 blend=over color=#000")).unwrap();
        let dir = format!("report-{fps}");
        let v = run(
            d,
            &[
                "compare",
                "a.fx",
                "-s",
                "dot.opacity=.5",
                "--all-frames",
                "-o",
                &dir,
            ],
        );
        assert_eq!(v["frames"], frames);
        assert_eq!(v["rgba_equal"], false);
        assert_eq!(v["changed_frames"], 1);
        assert_eq!(v["first_changed_frame"], index);
        assert_eq!(v["last_changed_frame"], index);
        assert_eq!(fs::read_dir(d.join(dir)).unwrap().count(), 1);
        let report: Value =
            serde_json::from_slice(&fs::read(d.join(v["report"].as_str().unwrap())).unwrap())
                .unwrap();
        assert_eq!(report["frames"], frames);
    }
    fs::write(d.join("a.fx"), "scene A fps=24 dur=10ms size=64x48 bg=transparent bloom=0\nfield edge expr=1 color=#110000 opacity=.005 blend=over").unwrap();
    let invisible = run(
        d,
        &[
            "compare",
            "a.fx",
            "-s",
            "edge.color=#220000",
            "--all-frames",
        ],
    );
    assert_eq!(invisible["rgba_equal"], false);
    assert_eq!(invisible["changed_frames"], 0);
    assert!(invisible.get("first_changed_frame").is_none());
}

#[test]
fn compare_uses_first_clock_for_samples_and_requires_matched_exports() {
    let root = tempdir().unwrap();
    let d = root.path();
    fs::write(
        d.join("a.fx"),
        "scene A fps=30 dur=3s size=64x48\nmark hit 3f\nflash cut at=hit dur=40ms",
    )
    .unwrap();
    for edit in ["scene.fps=60", "scene.dur=3.01s"] {
        let e = reject(
            d,
            &["compare", "a.fx", "-s", edit, "--all-frames", "-o", "bad"],
        );
        assert!(e.contains("sampled") && e.contains("fps"));
        assert!(!d.join("bad").exists());
    }
    let diff = run(
        d,
        &[
            "compare",
            "a.fx",
            "-s",
            "scene.fps=60",
            "-a",
            "hit,0f..62f",
            "-o",
            "sampled",
        ],
    );
    assert_eq!(diff["samples"], 64);
    assert_eq!(diff["hit_shift_ms"], -50.0);
    assert!(diff["changed_frames"].as_u64().unwrap() > 0);
    let report: Value =
        serde_json::from_slice(&fs::read(d.join("sampled/report.json")).unwrap()).unwrap();
    assert!((report["frames"][0]["time_s"].as_f64().unwrap() - 0.1).abs() < 1e-6);
    assert!(
        reject(
            d,
            &["compare", "a.fx", "a.fx", "-a", "0f..64f", "-o", "bad"]
        )
        .contains("64")
    );
    assert!(reject(d, &["compare", "a.fx", "a.fx", "-a", "0f", "--all-frames"]).contains("--at"));
    assert!(
        reject(d, &["compare", "a.fx", "a.fx", "-a", "3f..2f", "-o", "bad"]).contains("earlier")
    );
    assert!(!d.join("bad").exists());
}

#[test]
fn inline_math_and_mark_examples_can_be_used_verbatim() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let guide = run(dir, &["spec", "math,mark"]);
    let mark = &guide["mark"];
    let lines = mark["example"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    let source = format!(
        "scene Test size=96x64\n{lines}\n{}",
        guide["math"]["example"].as_str().unwrap()
    );
    fs::write(dir.join("source.fx"), source).unwrap();
    let mut args = vec!["check", "source.fx", "--audio"];
    args.extend(mark["edit"].as_str().unwrap().split_whitespace());
    assert_eq!(run(dir, &args)["marks"]["hit"], 0.6);
    let view = run(
        dir,
        &["frame", "source.fx", "-a", "hit-1f", "-o", "petals.png"],
    );
    assert!(view["metrics"]["area_pct"].as_f64().unwrap() > 0.);
}
