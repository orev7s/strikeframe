//! The manifest is the commit point. Keep immutable scene text in numbered
//! slots so a set writes one scene and undo/redo only rewrite the manifest.
mod links;

use super::{Edits, LIMIT, Shot, args::Work};
use crate::cli::output::at;
use links::Links;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{self, File, TryLockError},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    rc::Rc,
};
use strikeframe::scene::{Document, Result};

// Active + undo/redo + named checkpoints + one unpublished replacement.
const SLOTS: usize = 2 * LIMIT + 2;
const MAX_MANIFEST: u64 = 8 << 20;
const STATE: &str = "session.json";

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
struct Entry {
    slot: usize,
    crc: u32,
}

#[derive(Serialize, Deserialize)]
struct State {
    version: u32,
    revision: u64,
    source: PathBuf,
    original: u32,
    assets: BTreeMap<PathBuf, u32>,
    edits: Edits<Entry>,
}

impl<T> Edits<T> {
    fn map<U>(&self, mut f: impl FnMut(&T) -> Result<U>) -> Result<Edits<U>> {
        Ok(Edits {
            active: f(&self.active)?,
            history: self.history.iter().map(&mut f).collect::<Result<_>>()?,
            future: self.future.iter().map(&mut f).collect::<Result<_>>()?,
            checkpoints: self
                .checkpoints
                .iter()
                .map(|(name, shot)| Ok((name.clone(), f(shot)?)))
                .collect::<Result<_>>()?,
        })
    }
}

pub(super) struct Journal {
    root: PathBuf,
    _guard: File,
    original: u32,
    revision: u64,
    versions: Vec<(Entry, Rc<Shot>)>,
    links: Links,
    manifest: Option<u32>,
}

fn regular(path: &Path) -> Result<File> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(at(path, "missing or not a regular journal file"));
    }
    File::open(path).map_err(|e| at(path, e))
}

fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    regular(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| at(path, e))?;
    if bytes.len() as u64 > limit {
        return Err(at(path, "oversized journal file"));
    }
    Ok(bytes)
}

fn sync(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(dir)
        .and_then(|f| f.sync_all())
        .map_err(|e| at(dir, e))?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn publish(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap();
    // Under the writer lock one scratch name suffices. A killed writer can
    // leave at most one unpublished file, independent of the number of kills.
    let pending = dir.join(".pending");
    let write = || -> io::Result<()> {
        let mut temp = match File::create_new(&pending) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                fs::remove_file(&pending)?;
                File::create_new(&pending)?
            }
            result => result?,
        };
        temp.write_all(bytes)?;
        temp.sync_all()?;
        drop(temp);
        fs::rename(&pending, path)
    };
    write().map_err(|e| at(path, e))?;
    sync(dir)
        .map_err(|e| format!("{e}. Publication uncertain. Reopen with --resume and check status"))
}

fn ensure_parent(dir: &Path) -> Result<()> {
    let existing = dir
        .ancestors()
        .find(|p| p.is_dir())
        .ok_or("expected a journal parent directory")?;
    if dir == existing {
        return Ok(());
    }
    fs::create_dir_all(dir).map_err(|e| at(dir, e))?;
    for parent in dir.ancestors().skip(1) {
        sync(parent)?;
        if parent == existing {
            break;
        }
    }
    Ok(())
}

impl Journal {
    pub(super) fn create(dir: &Path, edits: &Edits) -> Result<Self> {
        let out = std::path::absolute(dir).map_err(|e| at(dir, e))?;
        let parent = out.parent().ok_or("expected a new journal directory")?;
        ensure_parent(parent)?;
        if out.symlink_metadata().is_ok() {
            return Err(at(
                dir,
                "use a fresh journal directory or fx session --resume DIR",
            ));
        }
        let stage = tempfile::Builder::new()
            .prefix(".fx-session-")
            .tempdir_in(parent)
            .map_err(|e| at(parent, e))?;
        let root = stage.path().to_owned();
        let guard = File::create_new(root.join("lock")).map_err(|e| at(dir, e))?;
        guard.try_lock().map_err(|e| at(dir, e))?;
        let mut journal = Self {
            root,
            _guard: guard,
            original: crc32fast::hash(edits.active.doc.text().as_bytes()),
            revision: 0,
            versions: vec![],
            links: Links::default(),
            manifest: None,
        };
        journal.commit(edits)?;
        fs::rename(stage.path(), &out).map_err(|e| at(dir, e))?;
        sync(parent)?;
        journal.root = out.canonicalize().map_err(|e| at(dir, e))?;
        Ok(journal)
    }

    pub(super) fn open(dir: &Path) -> Result<(Edits, Self)> {
        if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(at(dir, "expected a session journal directory, no symlinks"));
        }
        let root = dir.canonicalize().map_err(|e| at(dir, e))?;
        let guard = regular(&root.join("lock"))?;
        guard.try_lock().map_err(|e| match e {
            TryLockError::WouldBlock => at(dir, "session journal already in use"),
            TryLockError::Error(e) => at(dir, e),
        })?;
        let path = root.join(STATE);
        let bytes = read(&path, MAX_MANIFEST)?;
        let (state, crc): (State, u32) = serde_json::from_slice(&bytes)
            .map_err(|e| at(&path, format!("invalid session journal: {e}")))?;
        if state.version != 1
            || !state.source.is_absolute()
            || state.edits.history.len() + state.edits.future.len() > LIMIT
            || state.edits.checkpoints.len() > LIMIT
            || crc32fast::hash(&serde_json::to_vec(&state).map_err(|e| at(&path, e))?) != crc
        {
            return Err(at(&path, "damaged or incompatible session journal"));
        }
        let mut versions: Vec<(Entry, Rc<Shot>)> = vec![];
        let edits = state.edits.map(|entry| {
            if let Some((_, shot)) = versions.iter().find(|(e, _)| e == entry) {
                return Ok(shot.clone());
            }
            if entry.slot >= SLOTS || versions.iter().any(|(e, _)| e.slot == entry.slot) {
                return Err(at(&path, "invalid journal slot"));
            }
            let file = root.join(format!("{}.src", entry.slot));
            let bytes = read(&file, 1 << 20)?;
            if crc32fast::hash(&bytes) != entry.crc {
                return Err(at(&file, "damaged journal scene"));
            }
            let text = std::str::from_utf8(&bytes).map_err(|e| at(&file, e))?;
            let doc = Document::parse(text).map_err(|e| at(&file, e))?;
            let shot = Rc::new(Shot::compile(&state.source, &doc, &[])?);
            versions.push((*entry, shot.clone()));
            Ok(shot)
        })?;
        let journal = Self {
            root,
            _guard: guard,
            original: state.original,
            revision: state.revision,
            versions,
            links: Links::new(state.assets),
            manifest: Some(crc32fast::hash(&bytes)),
        };
        Ok((edits, journal))
    }

    pub(super) fn commit(&mut self, edits: &Edits) -> Result<u64> {
        let path = self.root.join(STATE);
        let mut revision = self.revision;
        if let Some(previous) = self.manifest {
            if crc32fast::hash(&read(&path, MAX_MANIFEST)?) != previous {
                return Err(at(&path, "journal changed on disk. Reopen with --resume"));
            }
            revision = revision
                .checked_add(1)
                .ok_or("journal revision limit reached")?;
        }
        let mut assets = self.links.pinned.clone();
        let mut versions = vec![];
        let refs = edits.map(|shot| {
            if let Some((entry, _)) = self.versions.iter().find(|(_, s)| Rc::ptr_eq(s, shot)) {
                versions.push((*entry, shot.clone()));
                return Ok(*entry);
            }
            // Only creation and set introduce a new shot. Reuse a slot only
            // after an earlier committed manifest stopped referring to it.
            let slot = (0..SLOTS)
                .find(|&i| !self.versions.iter().any(|(e, _)| e.slot == i))
                .ok_or("no free journal slot")?;
            self.links.pin(&self.root, shot, &mut assets)?;
            let text = shot.doc.text();
            let entry = Entry {
                slot,
                crc: crc32fast::hash(text.as_bytes()),
            };
            publish(&self.root.join(format!("{slot}.src")), text.as_bytes())?;
            versions.push((entry, shot.clone()));
            Ok(entry)
        })?;
        let state = State {
            version: 1,
            revision,
            source: edits.active.path.clone(),
            original: self.original,
            assets,
            edits: refs,
        };
        let crc = crc32fast::hash(&serde_json::to_vec(&state).map_err(|e| at(&path, e))?);
        let bytes = serde_json::to_vec(&(&state, crc)).map_err(|e| at(&path, e))?;
        if bytes.len() as u64 > MAX_MANIFEST {
            return Err("session journal index exceeds 8 MiB. Start a new journal".into());
        }
        publish(&path, &bytes)?;
        self.manifest = Some(crc32fast::hash(&bytes));
        self.revision = revision;
        self.versions = versions;
        self.links.pinned = state.assets;
        Ok(revision)
    }

    pub(super) fn status(&mut self, shot: &Shot, info: &mut Value) {
        info["journal"] = json!(self.root.to_string_lossy());
        info["revision"] = json!(self.revision);
        info["source_changed"] = json!(
            !shot.path.is_file()
                || !File::open(&shot.path)
                    .and_then(|f| {
                        let mut bytes = vec![];
                        f.take((1 << 20) + 1).read_to_end(&mut bytes)?;
                        Ok(crc32fast::hash(&bytes))
                    })
                    .is_ok_and(|crc| crc == self.original)
        );
        if let Err(error) = self.links.verify(shot, None) {
            info["asset_error"] = json!(error);
        }
    }

    pub(super) fn check_copy(&mut self, shot: &Shot, dest: &Path) -> Result<()> {
        self.output(shot, dest)?;
        self.links.verify(shot, Some(dest))
    }

    fn output(&self, shot: &Shot, dest: &Path) -> Result<()> {
        self.links.output(&self.root, &shot.path, dest)
    }

    pub(super) fn preflight(&mut self, shot: &Shot, work: &Work) -> Result<()> {
        self.links.verify(shot, None)?;
        match work {
            Work::Check { .. } | Work::Compare { out: None, .. } => Ok(()),
            Work::Inspect { out, .. } | Work::Compare { out: Some(out), .. } => {
                self.output(shot, out)
            }
            Work::Frame { file, .. } | Work::Sheet { file, .. } | Work::Render { file, .. } => {
                self.output(shot, &file.out)
            }
            Work::Audio { file, stems, .. } => {
                if let Some(dir) = stems {
                    self.output(shot, dir)?;
                }
                self.output(shot, &file.out)
            }
            Work::Sequence(b) | Work::Atlas { bundle: b, .. } => self.output(shot, &b.out),
        }
    }
}
