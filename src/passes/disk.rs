//! fsync data before publishing its name, and the directory before its cursor.
//! The checksums cover accidental damage. Job directories are trusted local data.
use super::{Job, Result, State, plan};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use strikeframe::scene::{Document, MAX_PLATE_BYTES, MAX_PLATE_FRAMES, Plate, Scene};
use tempfile::NamedTempFile;

#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    pub manual: bool,
    pub delay_ms: u64,
    // Old plans may already have receipts for a redundant automatic sheet.
    #[serde(default)]
    explicit_preview: bool,
    plan: u32,
    source: u32,
    assets: BTreeMap<String, Asset>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    plates: BTreeMap<String, SavedPlate>,
}

#[derive(Serialize, Deserialize)]
struct SavedPlate {
    name: String,
    sequence: bool,
    // Original file number -> checksum. Planned ranges may overlap or have gaps.
    frames: BTreeMap<u32, u32>,
}

impl SavedPlate {
    fn folder(&self) -> Result<&str> {
        if !self
            .name
            .strip_prefix("plate")
            .is_some_and(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err("invalid plate snapshot directory name".into());
        }
        Ok(&self.name)
    }
}

#[derive(Serialize, Deserialize)]
struct Asset {
    name: String,
    crc: u32,
}

pub(super) fn sync(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

pub(super) fn directory(dir: &Path) -> Result<()> {
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err(format!("{}: expected a directory, no symlinks", dir.display()).into());
    }
    Ok(())
}

pub(super) fn ensure(dir: &Path) -> Result<()> {
    match fs::create_dir(dir) {
        Ok(()) => sync(dir.parent().unwrap()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => directory(dir),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn file(path: &Path) -> Result<File> {
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(format!("{}: missing or not a regular job file", path.display()).into());
    }
    Ok(File::open(path)?)
}

pub(super) fn checksum(path: &Path) -> Result<u32> {
    let mut input = file(path)?;
    let mut crc = crc32fast::Hasher::new();
    let mut buf = [0; 65536];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            return Ok(crc.finalize());
        }
        crc.update(&buf[..n]);
    }
}

pub(super) fn verify(path: &Path, expected: u32) -> Result<()> {
    if checksum(path)? != expected {
        return Err(format!(
            "{}: file changed. Restore the original bytes before continuing",
            path.display()
        )
        .into());
    }
    Ok(())
}

pub(super) fn publish(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap();
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    sync(dir)
}

pub(super) fn write_json(path: &Path, value: &impl Serialize) -> Result<u32> {
    let data = serde_json::to_vec(value)?;
    publish(path, &data)?;
    Ok(crc32fast::hash(&data))
}

pub(super) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let reader = io::BufReader::new(file(path)?);
    Ok(serde_json::from_reader(reader).map_err(|e| format!("{}: {e}", path.display()))?)
}

fn text(input: impl Read) -> Result<String> {
    let mut s = String::new();
    input.take(1_048_577).read_to_string(&mut s)?;
    if s.len() > 1_048_576 {
        return Err("plan or scene exceeds 1 MiB".into());
    }
    Ok(s)
}

// Include muted samples as well. Paths can be indirectly specified by let
// aliases, which the scene compiler has already checked for missing IDs/cycles.
fn paths(doc: &Document) -> impl Iterator<Item = (&str, &str)> {
    doc.rows.iter().filter_map(|row| {
        if row.kind == "plate" {
            return None;
        }
        let mut path = row.value("path")?;
        while let Some(id) = path.strip_prefix('$') {
            path = doc.rows.iter().find(|r| r.id == id)?.value("value")?;
        }
        Some((row.id.as_str(), path))
    })
}

// Use the compiler for all aliases, including first and frames. Rebase never
// reads the old external paths, even while validating a proposed approval.
fn plate(doc: &Document) -> Result<Option<Plate>> {
    if doc.rows.iter().any(|r| r.kind == "plate") {
        return Ok(Scene::compile(doc, Path::new("."))?.plate);
    }
    Ok(None)
}

impl Snapshot {
    pub fn rebase(&self, doc: &Document) -> Result<Document> {
        let mut edits = vec![];
        for (id, key) in paths(doc) {
            let asset = self.assets.get(key).ok_or_else(|| {
                format!("'{key}' is outside the snapshot. Start a new job for new assets")
            })?;
            edits.push(format!("{id}.path=../../assets/{}", asset.name));
        }
        if let Some(p) = plate(doc)? {
            let saved = self
                .plates
                .get(&p.path)
                .filter(|s| s.sequence == p.frames.is_some())
                .ok_or_else(|| {
                    format!(
                        "plate '{}' is outside the snapshot. Start a new job",
                        p.path
                    )
                })?;
            if let Some(i) = p.indices().find(|i| !saved.frames.contains_key(i)) {
                return Err(format!(
                    "{}: {i:05}.png is outside the snapshot. Start a new job",
                    p.path
                )
                .into());
            }
            let file = if saved.sequence { "" } else { "/00000.png" };
            edits.push(format!(
                "{}.path=../../assets/{}{file}",
                p.id,
                saved.folder()?
            ));
        }
        Ok(doc.patch(&edits)?)
    }

    pub fn verify_assets(&self, root: &Path) -> Result<()> {
        let dir = root.join("assets");
        directory(&dir)?;
        for (input, asset) in &self.assets {
            verify(&dir.join(&asset.name), asset.crc)
                .map_err(|e| format!("asset '{input}': {e}"))?;
        }
        for (input, saved) in &self.plates {
            let folder = dir.join(saved.folder()?);
            directory(&folder)?;
            for (&i, &crc) in &saved.frames {
                verify(&folder.join(format!("{i:05}.png")), crc)
                    .map_err(|e| format!("plate '{input}': {e}"))?;
            }
        }
        Ok(())
    }
}

impl Job {
    pub fn create(
        plan_file: &Path,
        out: &Path,
        manual: bool,
        delay_ms: u64,
    ) -> Result<(Self, File)> {
        let plan_text = if plan_file == Path::new("-") {
            text(io::stdin().lock())?
        } else {
            text(File::open(plan_file).map_err(|e| format!("{}: {e}", plan_file.display()))?)?
        };
        let (input, passes) = plan::parse(&plan_text, true)?;
        let input = plan_file.with_file_name(input);
        let source = Document::parse(&text(
            File::open(&input).map_err(|e| format!("{}: {e}", input.display()))?,
        )?)?;
        let base = input.parent().unwrap();
        Self::initialize(out, source, base, &plan_text, passes, manual, delay_ms)
    }

    pub fn initialize(
        out: &Path,
        source: Document,
        base: &Path,
        plan_text: &str,
        passes: Vec<plan::Pass>,
        manual: bool,
        delay_ms: u64,
    ) -> Result<(Self, File)> {
        Scene::compile(&source, base)?;

        let out = std::path::absolute(out)?;
        if out.symlink_metadata().is_ok() {
            return Err(format!("{}: use a fresh job directory", out.display()).into());
        }
        let parent = out.parent().ok_or("expected a new job directory")?;
        fs::create_dir_all(parent)?;
        let temp = tempfile::Builder::new()
            .prefix(".fx-init-")
            .tempdir_in(parent)?;
        let root = temp.path();
        let guard = File::create_new(root.join("lock"))?;
        guard.try_lock()?;
        File::create_new(root.join("control"))?;
        let assets = root.join("assets");
        fs::create_dir(&assets)?;
        publish(&root.join("plan.txt"), plan_text.as_bytes())?;
        publish(&root.join("input.fx"), source.text().as_bytes())?;
        let mut snapshot = Snapshot {
            manual,
            delay_ms,
            explicit_preview: true,
            assets: BTreeMap::new(),
            plates: BTreeMap::new(),
            plan: crc32fast::hash(plan_text.as_bytes()),
            source: crc32fast::hash(source.text().as_bytes()),
        };
        let (mut bytes, mut count) = (0, 0);
        plan::validate(source.clone(), &passes, |doc| {
            if let Some(p) = plate(doc)? {
                let name = format!("plate{:04}", snapshot.plates.len());
                let saved = snapshot
                    .plates
                    .entry(p.path.clone())
                    .or_insert_with(|| SavedPlate {
                        name,
                        sequence: p.frames.is_some(),
                        frames: BTreeMap::new(),
                    });
                if saved.sequence != p.frames.is_some() {
                    return Err(
                        format!("{}: cannot be both a still and a directory", p.path).into(),
                    );
                }
                let folder = assets.join(saved.folder()?);
                if saved.frames.is_empty() {
                    p.preflight(base)?;
                    fs::create_dir(&folder)?;
                }
                let previous = saved.frames.len();
                for (i, path) in p.indices().zip(p.files(base)) {
                    if saved.frames.contains_key(&i) {
                        continue;
                    }
                    let data = strikeframe::render::checked_plate_png(&path)?;
                    count += 1;
                    bytes += data.len() as u64;
                    if count > MAX_PLATE_FRAMES || bytes > MAX_PLATE_BYTES {
                        return Err(
                            "plate snapshot exceeds 4096 PNGs or 4 GiB across all edits".into()
                        );
                    }
                    let mut copy = File::create_new(folder.join(format!("{i:05}.png")))?;
                    copy.write_all(&data)?;
                    copy.sync_all()?;
                    saved.frames.insert(i, crc32fast::hash(&data));
                }
                if previous != saved.frames.len() {
                    sync(&folder)?;
                }
            }
            for (_, key) in paths(doc) {
                if snapshot.assets.contains_key(key) {
                    continue;
                }
                let file = base.join(key);
                if !file.is_file() {
                    return Err(
                        format!("{}: missing asset or not a regular file", file.display()).into(),
                    );
                }
                let mut name = PathBuf::from(format!("{:04}", snapshot.assets.len()));
                if let Some(ext) = file.extension() {
                    name.set_extension(ext);
                }
                let dest = assets.join(&name);
                let mut copy = File::create_new(&dest)?;
                io::copy(&mut File::open(&file)?, &mut copy)?;
                copy.sync_all()?;
                snapshot.assets.insert(
                    key.into(),
                    Asset {
                        name: name.to_string_lossy().into_owned(),
                        crc: checksum(&dest)?,
                    },
                );
            }
            Ok(())
        })?;
        sync(&assets)?;
        let hash = write_json(&root.join("snapshot.json"), &snapshot)?;
        let mut job = Self {
            root: root.to_owned(),
            source,
            passes,
            snapshot,
            state: State::new(hash),
        };
        job.save()?;
        fs::rename(root, &out)?;
        sync(parent)?;
        job.root = out.canonicalize()?;
        Ok((job, guard))
    }

    pub fn read_state(root: &Path) -> Result<State> {
        let (state, crc): (State, u32) = read_json(&root.join("state.json"))?;
        if crc32fast::hash(&serde_json::to_vec(&state)?) != crc {
            return Err("job state changed or damaged".into());
        }
        Ok(state)
    }

    pub fn open(root: &Path, state: State) -> Result<Self> {
        verify(&root.join("snapshot.json"), state.snapshot)?;
        let snapshot: Snapshot = read_json(&root.join("snapshot.json"))?;
        verify(&root.join("plan.txt"), snapshot.plan)?;
        verify(&root.join("input.fx"), snapshot.source)?;
        let (_, passes) = plan::parse(
            &text(file(&root.join("plan.txt"))?)?,
            snapshot.explicit_preview,
        )?;
        let source = Document::parse(&text(file(&root.join("input.fx"))?)?)?;
        Scene::compile(&source, root)?;
        Ok(Self {
            root: root.to_owned(),
            source,
            passes,
            snapshot,
            state,
        })
    }

    pub fn save(&self) -> Result<()> {
        let crc = crc32fast::hash(&serde_json::to_vec(&self.state)?);
        write_json(&self.root.join("state.json"), &(&self.state, crc))?;
        Ok(())
    }
}
