//! Single-writer handoff. Only the runner holds the long-lived lock. Status
//! and stop take the short control lock even during a render or a blocked pipe.
use super::{Batch, Phase, Result, manifest};
use crate::passes::Command as Pass;
use serde_json::Value;
use std::{
    fs::{self, File, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempDir};

pub(super) fn sync(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

pub(super) fn publish(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap();
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    sync(dir)
}

fn check_path(path: &Path) -> Result<()> {
    if path.to_str().is_none_or(|s| s.contains(char::is_control)) {
        return Err("batch path must be UTF-8 with no control characters".into());
    }
    Ok(())
}

pub(super) fn regular(path: &Path) -> Result<File> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(format!("{}: expected a regular batch file", path.display()).into());
    }
    Ok(File::open(path)?)
}

pub(super) fn directory(path: &Path) -> strikeframe::scene::Result<()> {
    if path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        Ok(())
    } else {
        Err(format!(
            "{}: expected a directory, no symlinks",
            path.display()
        ))
    }
}

pub(super) fn stage(out: &Path) -> Result<(TempDir, PathBuf)> {
    check_path(out)?;
    let out = std::path::absolute(out)?;
    if out.symlink_metadata().is_ok() {
        return Err(format!("{}: use a fresh batch directory", out.display()).into());
    }
    let parent = out.parent().ok_or("expected a new batch directory")?;
    fs::create_dir_all(parent)?;
    let parent = parent.canonicalize()?;
    check_path(&parent)?;
    let temp = tempfile::Builder::new()
        .prefix(".fx-batch-")
        .tempdir_in(&parent)?;
    Ok((
        temp,
        parent.join(out.file_name().ok_or("expected a directory name")?),
    ))
}

pub(super) fn save(root: &Path, batch: &Batch) -> Result<()> {
    let crc = crc32fast::hash(&serde_json::to_vec(batch)?);
    publish(
        &root.join("batch.json"),
        &serde_json::to_vec(&(batch, crc))?,
    )
}

pub(super) fn read(root: &Path) -> Result<Batch> {
    let (b, crc): (Batch, u32) =
        serde_json::from_reader(io::BufReader::new(regular(&root.join("batch.json"))?))?;
    if crc != crc32fast::hash(&serde_json::to_vec(&b)?)
        || b.decisions.len() > b.passes.len()
        || b.passes.is_empty()
        || !(1..=64).contains(&b.shots.len())
        || b.shots.iter().any(|s| !manifest::valid_name(&s.name))
        || !(1..=32).contains(&b.jobs)
    {
        return Err("batch state changed or damaged".into());
    }
    directory(&root.join("shots"))?;
    Ok(b)
}

fn control(root: &Path) -> Result<File> {
    let lock = regular(&root.join("control"))?;
    lock.lock()?;
    Ok(lock)
}

fn clear_stop(root: &Path) -> Result<()> {
    match fs::remove_file(root.join("stop")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(()) => sync(root),
    }
}

pub(super) fn status(dir: &Path) -> strikeframe::scene::Result<Value> {
    directory(dir)?;
    Pass::Status {
        dir: dir.to_owned(),
    }
    .run()
}

pub(super) fn observe(dir: &Path, stop: bool) -> Result<Value> {
    let root = dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    check_path(&root)?;
    let gate = control(&root)?;
    let guard = regular(&root.join("lock"))?;
    let busy = match guard.try_lock_shared() {
        Ok(()) => false,
        Err(TryLockError::WouldBlock) => true,
        Err(e) => return Err(e.into()),
    };
    let batch = read(&root)?;
    // During approval preflight the last gate is still visible. A stop in
    // that interval must also prevent dispatch of the newly approved pass.
    if busy && stop && batch.phase != Phase::Done {
        publish(&root.join("stop"), b"pause")?;
    }
    let stopping = busy && root.join("stop").try_exists()?;
    drop(guard);
    drop(gate);
    Ok(batch.summary(&root, busy, stopping, true))
}

pub(super) fn open(dir: &Path) -> Result<(PathBuf, File, Batch)> {
    let root = dir
        .canonicalize()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    check_path(&root)?;
    let _gate = control(&root)?;
    let guard = regular(&root.join("lock"))?;
    guard.try_lock().map_err(|e| match e {
        TryLockError::WouldBlock => {
            "batch already running. Use fx batch status DIR or fx batch stop DIR".into()
        }
        TryLockError::Error(e) => e.to_string(),
    })?;
    let batch = read(&root)?;
    clear_stop(&root)?;
    Ok((root, guard, batch))
}

pub(super) fn commit(temp: TempDir, root: &Path, batch: &Batch) -> Result<File> {
    let dir = temp.path();
    let guard = File::create_new(dir.join("lock"))?;
    guard.try_lock()?;
    File::create_new(dir.join("control"))?;
    sync(&dir.join("shots"))?;
    save(dir, batch)?;
    fs::rename(dir, root)?;
    sync(root.parent().unwrap())?;
    Ok(guard)
}

pub(super) fn finish(root: &Path, guard: File) -> Result<()> {
    let _gate = control(root)?;
    clear_stop(root)?;
    drop(guard);
    Ok(())
}
