// Never open a destination for truncation. Publish a finished file in one step.
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};
use strikeframe::scene::Result;

pub(super) fn at(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}

pub(super) fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

pub(super) fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

pub(super) fn prepare(
    path: &Path,
    allowed: &[&str],
    force: bool,
    protect: &[PathBuf],
) -> Result<()> {
    if !allowed.contains(&extension(path).as_str()) {
        return Err(at(
            path,
            format!("expected .{} output", allowed.join(", .")),
        ));
    }
    match path.symlink_metadata() {
        Ok(m) => {
            if !m.is_file() {
                return Err(at(path, "refusing to replace a symlink or non-file"));
            }
            let target = path.canonicalize().map_err(|e| at(path, e))?;
            if protect
                .iter()
                .any(|p| p.canonicalize().is_ok_and(|src| src == target))
            {
                return Err(at(
                    path,
                    "output would overwrite an input. Choose a different path",
                ));
            }
            if !force {
                return Err(at(
                    path,
                    "already exists. Choose a new path or pass --force",
                ));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(at(path, e)),
    }
    fs::create_dir_all(parent(path)).map_err(|e| at(path, e))
}

pub(super) fn empty_dir(dir: &Path) -> Result<()> {
    if dir.is_symlink() || dir.as_os_str().is_empty() {
        return Err(at(dir, "expected a new or empty directory, not a symlink"));
    }
    fs::create_dir_all(dir).map_err(|e| at(dir, e))?;
    if fs::read_dir(dir).map_err(|e| at(dir, e))?.next().is_some() {
        return Err(at(dir, "choose a new or empty directory"));
    }
    Ok(())
}

pub(super) struct Staging(PathBuf);
impl Staging {
    pub fn new(dest: &Path) -> Result<Self> {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let base = parent(dest);
        fs::create_dir_all(base).map_err(|e| at(base, e))?;
        for _ in 0..128 {
            let id = ID.fetch_add(1, Ordering::Relaxed);
            let p = base.join(format!(".fx-{}-{id}.tmp", std::process::id()));
            match fs::create_dir(&p) {
                Ok(()) => return Ok(Self(p)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(at(dest, e)),
            }
        }
        Err(at(dest, "cannot allocate a temporary directory"))
    }
    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn publish(self, dest: &Path) -> Result<()> {
        // Rename onto an empty directory is not supported on every platform.
        if dest.exists() {
            fs::remove_dir(dest).map_err(|e| at(dest, e))?;
        }
        fs::rename(&self.0, dest).map_err(|e| at(dest, e))
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn save(path: &Path, text: &str, force: bool, protect: &[PathBuf]) -> Result<()> {
    prepare(path, &["fx"], force, protect)?;
    let stage = Staging::new(path)?;
    let tmp = stage.path().join("shot.fx");
    let write = || -> io::Result<()> {
        {
            let mut file = File::create_new(&tmp)?;
            file.write_all(text.as_bytes())?;
            if force && let Ok(meta) = path.metadata() {
                file.set_permissions(meta.permissions())?;
            }
            file.sync_all()?;
        }
        if force {
            fs::rename(&tmp, path)
        } else {
            // Atomic no-clobber publication even if another process won the race.
            fs::hard_link(&tmp, path)
        }
    };
    write().map_err(|e| at(path, e))
}
