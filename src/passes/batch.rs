//! Per-shot primitives for in-process scheduling. The caller owns scheduling,
//! shared review and the batch decision. Each job retains its own evidence.
use super::{Job, Result, check_path, disk, plan};
use std::{collections::BTreeMap, path::Path};
use strikeframe::scene::{self, Document};

/// The input snapshot identifies the prepared shot. Each edit vector is
/// indexed by the first zero-based pass it affects, including on retry.
pub(crate) fn batch_cursor(dir: &Path) -> scene::Result<(u32, BTreeMap<usize, Vec<String>>)> {
    let state = Job::read_state(dir).map_err(|e| e.to_string())?;
    disk::verify(&dir.join("snapshot.json"), state.snapshot).map_err(|e| e.to_string())?;
    Ok((state.snapshot, state.changes))
}

/// With the shot locked for reading, follow the committed receipt chain
/// backwards to a current-pass artifact. No need to scan movie frames,
/// reopen source assets or run an approval to verify one exported file.
pub(crate) fn batch_file_crc<'a>(
    dir: &Path,
    snapshot: u32,
    edits: impl Iterator<Item = (usize, &'a Vec<String>)>,
    pass: &str,
    done: bool,
    artifact: &Path,
) -> Result<u32> {
    use std::io::Read;

    let state = Job::read_state(dir)?;
    let phase = if done {
        super::Phase::Done
    } else {
        super::Phase::Waiting
    };
    if state.snapshot != snapshot
        || state.phase != phase
        || !edits
            .map(|(i, v)| (i, v.as_slice()))
            .eq(state.changes.iter().map(|(&i, v)| (i, v.as_slice())))
    {
        return Err("shot differs from the reviewed batch".into());
    }
    let mut expected = state.chain;
    let pi = state.pass.checked_sub(1).ok_or("missing shot pass")?;
    let job = Job::open(dir, state)?;
    let plan = job
        .passes
        .get(pi)
        .filter(|p| p.name == pass)
        .ok_or("shot pass changed")?;
    let folder = dir.join(plan.dir(pi));
    disk::directory(&folder)?;
    for (si, step) in plan.steps.iter().enumerate().rev() {
        let command = folder.join(step.dir(si));
        disk::directory(&command)?;
        let mut bytes = Vec::new();
        disk::file(&command.join("receipt.json"))?
            .take(16 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 16 * 1024 * 1024 || crc32fast::hash(&bytes) != expected {
            return Err("committed command receipt changed or too large".into());
        }
        let receipt: serde_json::Value = serde_json::from_slice(&bytes)?;
        if receipt["pass"] != pi || receipt["step"] != si {
            return Err("command history does not match the job".into());
        }
        if let Ok(file) = artifact.strip_prefix(&command) {
            let key = file.to_str().ok_or("expected UTF-8 artifact path")?;
            return Ok(serde_json::from_value(receipt["files"][key].clone())?);
        }
        expected = serde_json::from_value(receipt["previous"].clone())?;
    }
    Err("artifact is outside the current pass".into())
}

/// Publish an unstarted job from a scene or preset and a plan body. Relative
/// inputs are resolved against base before the job can be moved or resumed.
pub(crate) fn prepare(
    out: &Path,
    source: &str,
    base: &Path,
    edits: &[String],
    body: &str,
    manual: bool,
) -> scene::Result<()> {
    let initialize = || -> Result<()> {
        check_path(out)?;
        let plan_text = format!("input input.fx\n{body}");
        if plan_text.len() > 1_048_576 {
            return Err("plan exceeds 1 MiB".into());
        }
        let (_, passes) = plan::parse(&plan_text, true)?;
        let doc = Document::parse(source)?.patch(edits)?;
        Job::initialize(out, doc, base, &plan_text, passes, manual, 0)?;
        Ok(())
    };
    initialize().map_err(|e| e.to_string())
}

/// Validate without granting consent or writing to disk. An approval always
/// repeats the checks under its own writer lock, even after a successful probe.
pub(crate) fn preflight_approval(dir: &Path, name: &str, edits: &[String]) -> scene::Result<()> {
    let check = || -> Result<()> {
        let root = dir.canonicalize()?;
        check_path(&root)?;
        disk::file(&root.join("lock"))?;
        let job = Job::open(&root, Job::read_state(&root)?)?;
        job.verify_history()?;
        job.validate_approval(name, edits)
    };
    check().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use crate::passes::{Command, batch_cursor, preflight_approval, prepare};
    use std::{fs, sync::Barrier, thread};
    use strikeframe::render::Engine;

    const SCENE: &str = "scene shot dur=300ms fps=20 size=96x64
mark hit 100ms
flash glint at=hit dur=100ms
sfx audio sample at=hit dur=80ms path='local sample.wav'
";
    const BODY: &str = "pass first\nframe -a hit\npass final\nframe -a hit+1f\naudio\n";

    #[test]
    fn parallel_preparation_and_quiet_workers_keep_consent_and_assets_separate() {
        const N: usize = 12;
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let staging = root.join("staged");
        let jobs = root.join("shots");
        let barrier = Barrier::new(N);
        thread::scope(|scope| {
            for i in 0..N {
                let barrier = &barrier;
                let out = staging.join(i.to_string());
                let base = root.join(format!("source {i}"));
                scope.spawn(move || {
                    barrier.wait();
                    fs::create_dir(&base).unwrap();
                    let level = (i + 1) as f32 * 0.02;
                    strike_media::wav(&base.join("local sample.wav"), &[[level, -level]; 3840])
                        .unwrap();
                    let edits = [format!("hit.at={}ms", 100 + i)];
                    prepare(&out, SCENE, &base, &edits, BODY, true).unwrap();
                    assert!(prepare(&out, SCENE, &base, &[], BODY, true).is_err());
                    fs::remove_dir_all(base).unwrap();
                });
            }
        });
        fs::rename(staging, &jobs).unwrap();
        let snapshots: std::collections::HashSet<_> = (0..N)
            .map(|i| batch_cursor(&jobs.join(i.to_string())).unwrap().0)
            .collect();
        assert_eq!(snapshots.len(), N);
        thread::scope(|scope| {
            for i in 0..N {
                let barrier = &barrier;
                let dir = jobs.join(i.to_string());
                scope.spawn(move || {
                    barrier.wait();
                    let mut engine = Engine::new();
                    let resume = || Command::Resume { dir: dir.clone() };
                    let status = || Command::Status { dir: dir.clone() }.run().unwrap();
                    let approve = |name: &str, set: Vec<String>| Command::Approve {
                        dir: dir.clone(),
                        name: name.to_owned(),
                        set,
                    };
                    assert_eq!(status()["state"], "paused");
                    let (shot, edits) = batch_cursor(&dir).unwrap();
                    assert!(edits.is_empty());
                    let first = resume().run_quiet(&mut engine).unwrap();
                    assert_eq!(first["state"], "waiting");
                    assert_eq!(first["pass"], "first");
                    assert_eq!(first, status());
                    assert_eq!(first, resume().run_quiet(&mut engine).unwrap());
                    let text = fs::read_to_string(first["scene"].as_str().unwrap()).unwrap();
                    assert!(text.contains(&format!("hit {}ms", 100 + i)));
                    let cursor = dir.join("state.json");
                    let prior = fs::read(&cursor).unwrap();
                    assert!(preflight_approval(&dir, "final", &[]).is_err());
                    assert!(preflight_approval(&dir, "first", &["hit.at=bad".into()]).is_err());
                    let changes = vec![format!("glint.power={}", i + 1)];
                    preflight_approval(&dir, "first", &changes).unwrap();
                    assert_eq!(fs::read(&cursor).unwrap(), prior);
                    assert!(!dir.join("002-final").exists());
                    let last = approve("first", changes.clone())
                        .run_quiet(&mut engine)
                        .unwrap();
                    assert_eq!(last["state"], "waiting");
                    assert_eq!(last["pass"], "final");
                    assert_eq!(last, status());
                    assert!(preflight_approval(&dir, "first", &[]).is_err());
                    let text = fs::read_to_string(last["scene"].as_str().unwrap()).unwrap();
                    assert!(text.contains(&format!("power={}", i + 1)));
                    let done = approve("final", vec![]).run_quiet(&mut engine).unwrap();
                    assert_eq!(done["state"], "done");
                    assert_eq!(done, status());
                    let (saved, edits) = batch_cursor(&dir).unwrap();
                    assert_eq!(saved, shot);
                    assert_eq!(edits.len(), 1);
                    assert_eq!(edits[&1], changes);
                });
            }
        });
        let mixes: std::collections::HashSet<_> = (0..N)
            .map(|i| fs::read(jobs.join(format!("{i}/002-final/002-audio/mix.wav"))).unwrap())
            .collect();
        assert_eq!(mixes.len(), N);
    }

    #[test]
    fn cursor_rejects_swapped_snapshots_and_damaged_state_without_repairing_them() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        let shot = base.join("shot");
        let other = base.join("other");
        let body = "pass one\nframe\n";
        prepare(&shot, "scene a", base, &[], body, true).unwrap();
        prepare(&other, "scene b", base, &[], body, true).unwrap();
        let initial = batch_cursor(&shot).unwrap();
        assert_ne!(initial, batch_cursor(&other).unwrap());
        for name in ["snapshot.json", "state.json"] {
            let file = shot.join(name);
            let original = fs::read(&file).unwrap();
            let bad = if name == "snapshot.json" {
                fs::read(other.join(name)).unwrap()
            } else {
                String::from_utf8(original.clone())
                    .unwrap()
                    .replace("Work", "Done")
                    .into_bytes()
            };
            fs::write(&file, &bad).unwrap();
            assert!(batch_cursor(&shot).is_err());
            assert_eq!(fs::read(&file).unwrap(), bad);
            fs::write(file, original).unwrap();
            assert_eq!(batch_cursor(&shot).unwrap(), initial);
        }
    }

    #[test]
    fn preparation_rejects_invalid_input_and_auto_jobs_finish_without_gates() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        let out = base.join("new");
        let source = "scene shot size=96x64 dur=300ms\nmark hit 100ms\n";
        for body in [
            "pass x\nset hit.at=bad",
            "input other.fx\npass y\nframe",
            "pass z\nframe -o ../bad",
        ] {
            assert!(prepare(&out, source, base, &[], body, false).is_err());
            assert!(!out.exists());
        }
        prepare(&out, source, base, &[], BODY, false).unwrap();
        let mut engine = Engine::new();
        let end = Command::Resume { dir: out.clone() }
            .run_quiet(&mut engine)
            .unwrap();
        assert_eq!(end["state"], "done");
        assert_eq!(end["pass"], "final");
        assert!(preflight_approval(&out, "final", &[]).is_err());
    }
}
