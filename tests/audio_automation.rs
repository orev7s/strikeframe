//! Exercise the same editable take in one-shot, interactive and durable runs.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use strikeframe::scene::{Document, Scene};

const SOURCE: &str = "scene room size=64x48 bg=black fps=20 dur=250ms
mark hit 20ms
let travel -.8,.7
sfx door sample at=hit path='local take.wav' trim_start=10ms trim_end=210ms reverse=true pan=$travel gain_db=-15,-9 width=1,.4 // keep
sfx bolt crack at=hit+180ms dur=48ms gain_db=-12
";
const EDIT: &str = "travel.value=~-.8,.7";

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("test.fx"), SOURCE).unwrap();
    strike_media::wav(
        &dir.path().join("local take.wav"),
        &vec![[0.45, 0.16]; 12000],
    )
    .unwrap();
    dir
}

fn fx(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_fx"));
    cmd.current_dir(dir)
        .args(args)
        .env("PATH", "")
        .env_remove("FX_FFMPEG");
    cmd
}

fn run(dir: &Path, args: &[&str]) -> Value {
    let output = fx(dir, args).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn strict_scene_keys_and_constant_folding() {
    let compile = |args: &str| {
        let doc = Document::parse(&format!("scene Test\nsfx motor charge {args}")).unwrap();
        Scene::compile(&doc, Path::new("."))
    };
    for bad in [
        "pan=~1,1.01",
        "gain_db=0,NaN",
        "width=1,-1",
        "pan=0:0,-.1:1",
        "width=.4:0,.4:1",
        "gain_db=~.9:-6,.3:-8",
        "pan=~",
        "pan=0,,1",
        "pan_curve=1",
        "pitch=0,12",
        "gain_db=-6,25 mute=true",
    ] {
        let e = compile(bad).unwrap_err();
        assert!(e.contains("motor"), "{bad} {e}");
    }
    let many = "0,".repeat(127);
    assert!(compile(&format!("pan={many}1")).is_ok());
    assert!(compile(&format!("pan={many}0,1")).is_err());
    let flat = compile("pan=~.3,.3 gain_db=.2:-3 width=0,0").unwrap();
    let c = &flat.sounds[0];
    assert_eq!((c.pan, c.gain_db, c.width), (0.3, -3.0, 0.0));
    assert!(c.pan_curve.is_none() && c.gain_db_curve.is_none() && c.width_curve.is_none());
}

#[test]
fn patch_session_and_comparison_change_only_the_requested_automation() {
    let tmp = fixture();
    let dir = tmp.path();
    let read = |name: &str| fs::read(dir.join(name)).unwrap();
    let bad = fx(
        dir,
        &["patch", "test.fx", EDIT, "door.width=0,3", "--in-place"],
    )
    .output()
    .unwrap();
    assert!(!bad.status.success());
    assert_eq!(read("test.fx"), SOURCE.as_bytes());
    run(dir, &["patch", "test.fx", EDIT, "-o", "edited.fx"]);
    assert_eq!(
        read("edited.fx"),
        SOURCE.replace("travel -.8", "travel ~-.8").as_bytes()
    );
    let result = run(dir, &["compare", "test.fx", "edited.fx", "-o", "delta"]);
    assert_eq!(result["audio_changed"], true);
    let report: Value = serde_json::from_slice(&read("delta/report.json")).unwrap();
    assert_eq!(report["changed_fields"], json!({"door":["pan"]}));
    assert!(report["frames"].as_array().unwrap().is_empty());

    let mut session = fx(dir, &["session", "test.fx"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(session.stdin.take().unwrap(),"set {EDIT}\nset door.pan=0 door.width=1,3\naudio -o live.wav\nundo\naudio -o old.wav\nredo\nwrite -o saved.fx\nquit").unwrap();
    let output = session.wait_with_output().unwrap();
    assert!(output.status.success());
    let lines: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(lines.len(), 8);
    assert!(lines[1]["error"].as_str().unwrap().contains("width"));
    assert!(read("old.wav") == read("delta/before.wav"));
    assert!(read("live.wav") == read("delta/after.wav"));
    assert_eq!(read("saved.fx"), read("edited.fx"));
    assert_eq!(read("test.fx"), SOURCE.as_bytes());
}

// Concatenate only PCM packets, skipping video and the duplicate AVI index.
fn avi_audio(bytes: &[u8]) -> Vec<u8> {
    let mut at = bytes.windows(4).position(|h| h == b"movi").unwrap() + 4;
    let mut pcm = vec![];
    while &bytes[at..at + 4] != b"idx1" {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        if &bytes[at..at + 4] == b"01wb" {
            pcm.extend_from_slice(&bytes[at + 8..at + 8 + size]);
        }
        at += 8 + size + (size & 1);
    }
    pcm
}

#[test]
fn job_snapshot_stems_inspect_and_movie_share_one_automated_mix() {
    let tmp = fixture();
    let dir = tmp.path();
    let read = |name: &str| fs::read(dir.join(name)).unwrap();
    let audio = run(
        dir,
        &[
            "audio",
            "test.fx",
            "-s",
            EDIT,
            "-o",
            "direct.wav",
            "--stems",
            "layers",
        ],
    );
    assert_eq!(audio["limited_frames"], 0);
    fs::write(
        dir.join("job.plan"),
        format!("input test.fx\npass mix\nset {EDIT}\naudio --stems layers\nrender\ninspect\n"),
    )
    .unwrap();
    let job = run(dir, &["run", "job.plan", "-o", "work"]);
    assert_eq!(job["state"], "done");
    let root = "work/001-mix";
    let master = read("direct.wav");
    assert!(master == read(&format!("{root}/002-audio/mix.wav")));
    assert!(master == read(&format!("{root}/004-inspect/review/mix.wav")));
    for stem in ["door", "bolt"] {
        let name = format!("layers/{stem}.wav");
        assert!(read(&name) == read(&format!("{root}/002-audio/{name}")));
    }
    let pcm = avi_audio(&read(&format!("{root}/003-render/movie.avi")));
    assert_eq!(pcm.len(), 12000 * 4);
    // The native AVI is 16-bit. The WAV is 24-bit. Allow one 16-bit LSB for rounding.
    let (pairs, _) = pcm.as_chunks::<2>();
    let (triples, _) = master[44..].as_chunks::<3>();
    for (&pair, &[_, lo, hi]) in pairs.iter().zip(triples) {
        let movie = i16::from_le_bytes(pair) as i32;
        let wav = i16::from_le_bytes([lo, hi]) as i32;
        assert!((movie - wav).abs() <= 1);
    }
}
