//! Linked media stays relative to the scene. Remember content checksums so a
//! resumed edit never silently adopts a replaced file under an old name.
use super::Shot;
use crate::cli::output::{at, parent};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata},
    io::{self, Read},
    path::{Path, PathBuf},
};
use strikeframe::scene::{MAX_PLATE_BYTES, Result};

const MAX_LINKS: usize = 8192;

#[derive(Default)]
pub(super) struct Links {
    pub pinned: BTreeMap<PathBuf, u32>,
    cache: BTreeMap<PathBuf, (Metadata, u32)>,
}

// Include muted samples, which the compiler leaves out of scene.sounds.
// The compiler already checked all variable references and cycles.
fn paths(shot: &Shot) -> impl Iterator<Item = PathBuf> + '_ {
    shot.doc
        .rows
        .iter()
        .filter_map(move |row| {
            if row.kind == "plate" {
                return None;
            }
            let mut value = row.value("path")?;
            while let Some(id) = value.strip_prefix('$') {
                value = shot.doc.rows.iter().find(|r| r.id == id)?.value("value")?;
            }
            Some(PathBuf::from(value))
        })
        .chain(shot.scene.plate.iter().flat_map(|p| p.files(Path::new(""))))
}

#[cfg(unix)]
fn unchanged(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (a.dev(), a.ino(), a.len(), a.ctime(), a.ctime_nsec())
        == (b.dev(), b.ino(), b.len(), b.ctime(), b.ctime_nsec())
}
#[cfg(not(unix))]
fn unchanged(_: &Metadata, _: &Metadata) -> bool {
    false
}

impl Links {
    pub(super) fn new(pinned: BTreeMap<PathBuf, u32>) -> Self {
        Self {
            pinned,
            ..Self::default()
        }
    }

    fn checksum(&mut self, path: &Path) -> Result<u32> {
        let meta = fs::metadata(path).map_err(|e| at(path, e))?;
        if !meta.is_file() || meta.len() > MAX_PLATE_BYTES {
            return Err(at(path, "expected a regular linked file up to 4 GiB"));
        }
        if let Some((prev, crc)) = self.cache.get(path)
            && unchanged(prev, &meta)
        {
            return Ok(*crc);
        }
        let mut file = File::open(path)
            .map_err(|e| at(path, e))?
            .take(meta.len() + 1);
        let mut crc = crc32fast::Hasher::new();
        let mut buf = [0; 65536];
        loop {
            let n = file.read(&mut buf).map_err(|e| at(path, e))?;
            if n == 0 {
                break;
            }
            crc.update(&buf[..n]);
        }
        if file.limit() != 1 {
            return Err(at(path, "linked file size changed while reading it"));
        }
        let crc = crc.finalize();
        if self.cache.len() >= MAX_LINKS {
            self.cache.clear();
        }
        self.cache.insert(path.to_owned(), (meta, crc));
        Ok(crc)
    }

    pub(super) fn pin(
        &mut self,
        root: &Path,
        shot: &Shot,
        assets: &mut BTreeMap<PathBuf, u32>,
    ) -> Result<()> {
        if let Some(plate) = &shot.scene.plate {
            plate.preflight(&shot.scene.base)?;
        }
        for name in paths(shot) {
            let path = shot.scene.base.join(name);
            if !assets.contains_key(&path) && location(&path)?.starts_with(root) {
                return Err(at(&path, "keep linked files outside the journal"));
            }
            let crc = self.checksum(&path)?;
            if assets
                .insert(path.clone(), crc)
                .is_some_and(|old| old != crc)
            {
                return Err(changed(&path));
            }
            if assets.len() > MAX_LINKS {
                return Err(format!(
                    "a journal can reference up to {MAX_LINKS} files. Start a new journal"
                ));
            }
        }
        Ok(())
    }

    pub(super) fn verify(&mut self, shot: &Shot, copy: Option<&Path>) -> Result<()> {
        for name in paths(shot) {
            let path = shot.scene.base.join(&name);
            let crc = self.checksum(&path)?;
            if self.pinned.get(&path) != Some(&crc) {
                return Err(changed(&path));
            }
            if let Some(out) = copy {
                let other = parent(out).join(&name);
                if other != path && self.checksum(&other)? != crc {
                    return Err(at(
                        &other,
                        "copy would use different media. Write beside the source or copy the linked files too",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(super) fn output(&self, root: &Path, source: &Path, dest: &Path) -> Result<()> {
        let target = location(dest)?;
        if target.starts_with(root) {
            return Err(at(dest, "choose an output outside the session journal"));
        }
        if std::iter::once(source)
            .chain(self.pinned.keys().map(PathBuf::as_path))
            .any(|p| location(p).is_ok_and(|p| p.starts_with(&target)))
        {
            return Err(at(
                dest,
                "output would overwrite an input. Choose a different path",
            ));
        }
        Ok(())
    }
}

fn changed(path: &Path) -> String {
    at(
        path,
        "linked file changed. Restore its original bytes or set a new path",
    )
}

// Resolve aliases even if a linked file was deleted or an output parent
// doesn't exist yet. Do not let --force recreate an input at a missing path.
fn location(path: &Path) -> Result<PathBuf> {
    if let Ok(existing) = path.canonicalize() {
        return Ok(existing);
    }
    let absolute = std::path::absolute(path).map_err(|e| at(path, e))?;
    let mut resolved = PathBuf::new();
    for part in absolute.components() {
        if part == std::path::Component::ParentDir {
            resolved.pop();
            continue;
        }
        resolved.push(part);
        match resolved.canonicalize() {
            Ok(p) => resolved = p,
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(at(path, e)),
        }
    }
    Ok(resolved)
}
