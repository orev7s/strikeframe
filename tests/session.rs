//! Drive the public, line-oriented protocol one acknowledgement at a time.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};
use tempfile::{TempDir, tempdir};

const FILE: &str = "my shot.fx";
const NEW: &[&str] = &[FILE, "--journal", "take"];
const RESUME: &[&str] = &["--resume", "take"];
const SCENE: &str = "scene Test size=72x48 dur=300ms fps=20\nmark hit 1f\nflash glint at=hit dur=80ms // keep this\nsfx knock impact at=hit dur=90ms\n";

fn fixture() -> TempDir {
    let root = tempdir().unwrap();
    fs::write(root.path().join(FILE), SCENE).unwrap();
    root
}

fn fx(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_fx"));
    cmd.current_dir(dir)
        .arg("session")
        .args(args)
        .env("PATH", "")
        .env_remove("FX_FFMPEG")
        .env("RAYON_NUM_THREADS", "2");
    cmd
}

fn reject(dir: &Path, args: &[&str]) -> String {
    let result = fx(dir, args).output().unwrap();
    assert!(
        !result.status.success() && result.stdout.is_empty(),
        "{args:?}"
    );
    let reply: Value = serde_json::from_slice(&result.stderr).unwrap();
    reply["error"].as_str().unwrap().to_owned()
}

struct Pipe {
    child: Child,
    reader: BufReader<ChildStdout>,
}

impl Pipe {
    fn open(dir: &Path, args: &[&str]) -> Self {
        let mut child = fx(dir, args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let reader = BufReader::new(child.stdout.take().unwrap());
        Self { child, reader }
    }

    fn line(&mut self, text: &str) -> Value {
        writeln!(self.child.stdin.as_mut().unwrap(), "{text}").unwrap();
        let mut reply = String::new();
        assert!(self.reader.read_line(&mut reply).unwrap() > 0, "{text}");
        serde_json::from_str(&reply).unwrap()
    }

    fn ok(&mut self, text: &str) -> Value {
        let reply = self.line(text);
        assert!(reply.get("error").is_none(), "{text}: {reply}");
        reply
    }

    fn error(&mut self, text: &str) -> String {
        let reply = self.line(text);
        assert!(reply["error"].is_string(), "{text}: {reply}");
        reply["error"].as_str().unwrap().to_owned()
    }

    fn close(mut self) {
        self.child.stdin.take();
        assert!(self.child.wait().unwrap().success());
        assert!(self.reader.fill_buf().unwrap().is_empty());
    }
}

#[test]
fn acknowledged_edits_survive_kill_eof_quit_move_and_new_cwd() {
    let root = fixture();
    let d = root.path();
    let mut p = Pipe::open(d, NEW);
    assert_eq!(p.ok("status")["revision"], 0);
    assert!(reject(d, RESUME).contains("already in use"));
    assert!(reject(d, NEW).contains("fresh"));
    p.ok("checkpoint base");
    p.ok("set hit.at=2f glint.width=.6");
    p.error("set hit.at=3f glint.width=-10");
    p.error("set hit.at='bad");
    p.error("checkpoint base");
    p.error("rollback missing");
    assert_eq!(p.ok("show hit")["args"]["at"], "2f");
    p.ok("checkpoint 'second version'");
    p.ok("write -o saved.fx");
    p.ok("set hit.at=3f");
    assert_eq!(p.ok("undo"), json!({"undo":true,"revision":5}));
    p.child.kill().unwrap();
    assert!(!p.child.wait().unwrap().success());

    // A previous write is never replayed. Reopen after moving just the journal.
    let expected = SCENE
        .replace("1f", "2f")
        .replace("80ms //", "80ms width=.6 //");
    assert_eq!(fs::read_to_string(d.join("saved.fx")).unwrap(), expected);
    fs::rename(d.join("saved.fx"), d.join("expected.fx")).unwrap();
    let other = d.join("new cwd");
    fs::create_dir(&other).unwrap();
    fs::rename(d.join("take"), other.join("take")).unwrap();
    let mut p = Pipe::open(&other, RESUME);
    let info = p.ok("status");
    assert_eq!(info["checkpoints"], json!(["base", "second version"]));
    assert_eq!(
        (info["undo"].as_u64(), info["redo"].as_u64()),
        (Some(1), Some(1))
    );
    assert_eq!(info["revision"], 5);
    assert_eq!(p.ok("show")["source"], expected);
    assert_eq!(p.ok("check -s hit.at=4f")["marks"]["hit"], 0.2);
    let parity = p.ok("compare ../expected.fx --all-frames");
    assert_eq!(parity["frames"], 6);
    assert_eq!(parity["rgba_equal"], true);
    assert_eq!(parity["audio_changed"], false);
    assert_eq!(p.ok("redo")["revision"], 6);
    assert_eq!(p.ok("show hit")["args"]["at"], "3f");
    assert_eq!(p.ok("rollback base")["revision"], 7);
    p.close(); // EOF
    let mut p = Pipe::open(&other, RESUME);
    assert_eq!(p.ok("show")["source"], SCENE);
    p.ok("undo");
    assert_eq!(p.ok("show hit")["args"]["at"], "3f");
    p.ok("rollback 'second version'");
    p.error("redo");
    p.ok("quit");
    p.close();
    let mut p = Pipe::open(&other, RESUME);
    assert_eq!(p.ok("show")["source"], expected);
    assert_eq!(p.ok("status")["revision"], 9);
    p.close();
    assert!(!d.join("saved.fx").exists() && !other.join("saved.fx").exists());
    assert_eq!(fs::read_to_string(d.join(FILE)).unwrap(), SCENE);
}

#[test]
fn publication_failure_leaves_live_and_reopened_state_unchanged() {
    let root = fixture();
    let d = root.path();
    let mut p = Pipe::open(d, NEW);
    p.ok("checkpoint a");
    // Make atomic publication of the next scene fail even as root.
    let blocker = d.join("take/1.src");
    fs::create_dir(&blocker).unwrap();
    p.error("set hit.at=4f");
    assert_eq!(p.ok("show")["source"], SCENE);
    assert_eq!(p.ok("status")["revision"], 1);
    fs::remove_dir(blocker).unwrap();
    assert!(d.join("take/.pending").is_file());
    p.ok("set hit.at=2f");
    assert!(!d.join("take/.pending").exists());
    let manifest = d.join("take/session.json");
    let saved = fs::read(&manifest).unwrap();
    fs::write(&manifest, b"truncated").unwrap();
    for line in ["undo", "rollback a", "checkpoint b", "set hit.at=3f"] {
        p.error(line);
    }
    assert_eq!(p.ok("status")["checkpoints"], json!(["a"]));
    assert_eq!(p.ok("show hit")["args"]["at"], "2f");
    p.close();
    assert!(reject(d, RESUME).contains("invalid session journal"));
    let mut altered: Value = serde_json::from_slice(&saved).unwrap();
    altered[0]["revision"] = json!(999);
    fs::write(&manifest, altered.to_string()).unwrap();
    assert!(reject(d, RESUME).contains("damaged"));
    fs::write(&manifest, &saved).unwrap();
    let mut p = Pipe::open(d, RESUME);
    assert_eq!(p.ok("status")["revision"], 2);
    assert_eq!(p.ok("undo")["revision"], 3);
    p.close();
    // Even a damaged redo target must prevent opening a partial journal.
    fs::write(d.join("take/1.src"), SCENE).unwrap();
    assert!(reject(d, RESUME).contains("damaged journal scene"));
}

#[cfg(unix)]
#[test]
fn symlinks_and_different_spellings_cannot_bypass_protection() {
    use std::os::unix::fs::symlink;
    let root = fixture();
    let d = root.path();
    let mut p = Pipe::open(d, &[FILE, "--journal", "two levels/take"]);
    p.ok("set hit.at=3f");
    symlink("two levels/take", d.join("alias")).unwrap();
    symlink(".", d.join("here")).unwrap();
    p.error("write -o alias/subdir/out.fx");
    p.error("write -o 'here/my shot.fx' --force");
    p.error("write -o 'here/missing/../my shot.fx' --force");
    assert_eq!(fs::read_to_string(d.join(FILE)).unwrap(), SCENE);
    assert!(!d.join("alias/subdir").exists());
    p.close();
    assert!(reject(d, &["--resume", "alias"]).contains("symlinks"));
    let manifest = d.join("two levels/take/session.json");
    fs::rename(&manifest, d.join("saved.json")).unwrap();
    symlink("../../saved.json", &manifest).unwrap();
    assert!(reject(d, &["--resume", "two levels/take"]).contains("regular"));
}

#[test]
fn saved_inputs_changed_or_removed_stay_protected() {
    let root = fixture();
    let d = root.path();
    let mut p = Pipe::open(d, NEW);
    p.ok("set hit.at=2f");
    fs::write(d.join(FILE), "external edit").unwrap();
    assert_eq!(p.ok("status")["source_changed"], true);
    assert!(p.error("write --in-place").contains("write -o"));
    p.error("write -o 'my shot.fx' --force");
    p.error("write -o take/inside.fx");
    p.error("audio -o take/extra.wav");
    p.error("sequence -o take/out");
    assert_eq!(fs::read_to_string(d.join(FILE)).unwrap(), "external edit");
    p.close();
    fs::remove_file(d.join(FILE)).unwrap();
    let mut p = Pipe::open(d, RESUME);
    assert_eq!(p.ok("status")["source_changed"], true);
    p.error("write -o 'take/../my shot.fx'");
    p.ok("write -o recovered.fx");
    p.close();
    assert!(!d.join(FILE).exists());
    assert_eq!(
        fs::read_to_string(d.join("recovered.fx")).unwrap(),
        SCENE.replace("1f", "2f")
    );
}

#[test]
fn links_follow_the_source_and_detect_replacement_even_across_undo() {
    let root = fixture();
    let d = root.path();
    let assets = d.join("source folder");
    fs::create_dir(&assets).unwrap();
    let first = assets.join("my plate.png");
    let second = assets.join("other.png");
    strike_media::png(&first, 8, 8, &[50, 60, 70, 255].repeat(64)).unwrap();
    strike_media::png(&second, 8, 8, &[45, 35, 23, 255].repeat(64)).unwrap();
    let original = fs::read(&first).unwrap();
    fs::write(
        assets.join(FILE),
        format!("{SCENE}let image 'my plate.png'\nplate bg path=$image\n"),
    )
    .unwrap();
    let mut p = Pipe::open(d, &["source folder/my shot.fx", "--journal", "take"]);
    p.ok("checkpoint a");
    p.error("set image.value=missing.png");
    p.ok("set image.value=other.png");
    p.error("frame -o 'source folder/my plate.png' --force");
    assert_eq!(fs::read(&first).unwrap(), original);
    p.close();
    let mut p = Pipe::open(&assets, &["--resume", "../take"]);
    p.ok("check");
    fs::write(&first, fs::read(&second).unwrap()).unwrap();
    p.ok("undo");
    assert!(p.ok("status")["asset_error"].is_string());
    assert!(p.error("check").contains("changed"));
    p.error("write -o stale.fx");
    p.error("set hit.at=3f");
    p.ok("show");
    p.close();
    let mut p = Pipe::open(d, RESUME);
    p.error("frame -o stale.png");
    fs::write(&first, original).unwrap();
    p.ok("check");
    p.ok("redo");
    fs::copy(&first, d.join("other.png")).unwrap();
    assert!(p.error("write -o copy.fx").contains("different media"));
    assert!(!d.join("copy.fx").exists());
    fs::copy(&second, d.join("other.png")).unwrap();
    p.ok("write -o copy.fx");
    p.ok("write -o 'source folder/copy.fx'");
    p.close();
    assert!(!d.join("stale.png").exists());
    assert!(!assets.join("stale.fx").exists());
}

#[test]
fn history_reuses_only_unreferenced_slots_and_preserves_old_checkpoints() {
    let root = fixture();
    let d = root.path();
    let mut p = Pipe::open(d, NEW);
    for i in 0..100 {
        if i < 32 {
            p.ok(&format!("checkpoint v{i}"));
        }
        p.ok(&format!("set scene.seed={i}"));
    }
    p.error("checkpoint overflow");
    p.close();
    assert!(fs::read_dir(d.join("take")).unwrap().count() <= 68);
    let mut p = Pipe::open(d, RESUME);
    assert_eq!(p.ok("status")["undo"], 32);
    for _ in 0..32 {
        p.ok("undo");
    }
    p.error("undo");
    assert_eq!(p.ok("show scene")["args"]["seed"], "67");
    p.ok("rollback v31");
    assert_eq!(p.ok("show scene")["args"]["seed"], "30");
    p.ok("rollback v0");
    assert_eq!(p.ok("show")["source"], SCENE);
    p.close();
}

#[test]
fn journals_are_opt_in_and_require_unambiguous_arguments() {
    let root = fixture();
    let d = root.path();
    for args in [
        &[][..],
        &["--journal", "take"],
        &["--resume", "take"],
        &[FILE, "--resume", "take"],
        &[FILE, "--resume", "take", "--journal", "new"],
        &["-", "--journal", "take"],
    ] {
        reject(d, args);
    }
    let mut p = Pipe::open(d, &[FILE]);
    assert_eq!(
        p.ok("set hit.at=3f"),
        json!({"set":["hit.at=3f"],"warnings":[]})
    );
    p.close();
    assert_eq!(fs::read_to_string(d.join(FILE)).unwrap(), SCENE);
    assert_eq!(fs::read_dir(d).unwrap().count(), 1);
}
