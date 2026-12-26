//! The scene lexer owns quoting and comments. Passes are still native plans.
use super::{Shot, store};
use crate::{cli, passes};
use rayon::prelude::*;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};
use strikeframe::{
    render::GlbFootprint,
    scene::{self, Document, Kind, Result, Scene, split},
};

const MIB: u64 = 1 << 20;

struct Entry {
    name: String,
    line: usize,
    file: Option<String>,
    inline: String,
    at: Option<String>,
    edits: Vec<String>,
}

pub(super) struct Manifest {
    base: PathBuf,
    entries: Vec<Entry>,
    body: String,
    pub names: Vec<String>,
}

fn read(input: impl Read) -> Result<String> {
    let mut s = String::new();
    input
        .take(1_048_577)
        .read_to_string(&mut s)
        .map_err(|e| e.to_string())?;
    if s.len() > 1_048_576 {
        return Err("manifest or scene exceeds 1 MiB".into());
    }
    Ok(s)
}

fn file(path: &Path) -> Result<String> {
    if !path.is_file() {
        return Err(format!("{}: missing or not a regular file", path.display()));
    }
    read(File::open(path).map_err(|e| format!("{}: {e}", path.display()))?)
}

pub(super) fn valid_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        && !matches!(upper.as_str(), "NUL" | "CON" | "PRN" | "AUX")
        && !(upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit())
}

impl Manifest {
    pub fn load(path: &Path) -> Result<Self> {
        let text = if path == Path::new("-") {
            read(io::stdin().lock())?
        } else {
            file(path)?
        };
        let mut seen = HashSet::new();
        let mut manifest = Self {
            base: path.parent().unwrap_or(Path::new(".")).to_owned(),
            entries: vec![],
            body: String::new(),
            names: vec![],
        };
        for (i, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = i + 1;
            let words = split(raw).map_err(|e| format!("batch line {line}: {e}"))?;
            let verb = words.first().map(String::as_str);
            if verb == Some("pass") {
                if words.len() != 2 || words[1].contains("{at}") || manifest.names.len() >= 128 {
                    return Err(format!(
                        "batch line {line}: expected pass NAME (up to 128 passes)"
                    ));
                }
                if manifest.names.is_empty() {
                    // The implicit input occupies line one in every saved plan.
                    manifest.body.push_str(&"\n".repeat(i.saturating_sub(1)));
                }
                manifest.names.push(words[1].clone());
            }
            if !manifest.names.is_empty() {
                manifest.body.push_str(raw);
                manifest.body.push('\n');
            } else if verb == Some("shot") {
                let name = words.get(1).map(String::as_str).unwrap_or("");
                if !valid_name(name) || !seen.insert(name.to_ascii_lowercase()) {
                    return Err(format!(
                        "batch line {line}: use a unique portable shot name (1..64 letters, digits, _ or -), got '{name}'"
                    ));
                }
                if seen.len() > 64 {
                    return Err("use 1..64 shots per batch".into());
                }
                let mut args = words.into_iter().skip(1);
                let name = args.next().unwrap();
                let mut args = args.peekable();
                let file = args.next_if(|s| !s.starts_with("at="));
                let mut entry = Entry {
                    name,
                    line,
                    file,
                    at: None,
                    inline: String::new(),
                    edits: vec![],
                };
                for word in args {
                    if let Some(at) = word.strip_prefix("at=") {
                        if entry.at.replace(at.into()).is_some() {
                            return Err(format!("batch line {line}: duplicate at= time"));
                        }
                    } else {
                        entry.edits.push(word);
                    }
                }
                manifest.entries.push(entry);
            } else if let Some(entry) = manifest.entries.last_mut().filter(|e| e.file.is_none()) {
                entry.inline.push_str(raw);
                entry.inline.push('\n');
            } else if verb.is_some() {
                return Err(format!(
                    "batch line {line}: expected shot NAME @preset, shot NAME FILE.fx or pass NAME"
                ));
            }
        }
        if manifest.entries.is_empty() {
            return Err(
                "start with shot NAME @preset, shot NAME FILE.fx or shot NAME followed by a scene"
                    .into(),
            );
        }
        if manifest.names.is_empty() {
            manifest.names.push("proof".into());
        }
        Ok(manifest)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn prepare(&self, pool: &rayon::ThreadPool, root: &Path) -> Result<Vec<Shot>> {
        let results = pool.install(|| {
            self.entries
                .par_iter()
                .map(|e| self.prepare_one(e, root))
                .collect::<Vec<_>>()
        });
        // A typo in a shared pass should be explained once, even for 64 shots.
        let mut errors = Vec::<(String, Vec<String>)>::new();
        let mut shots = Vec::with_capacity(results.len());
        for (entry, result) in self.entries.iter().zip(results) {
            match result {
                Ok(s) => shots.push(s),
                Err(message) => {
                    let id = format!("'{}' (line {})", entry.name, entry.line);
                    if let Some((_, ids)) = errors.iter_mut().find(|(e, _)| *e == message) {
                        ids.push(id);
                    } else {
                        errors.push((message, vec![id]));
                    }
                }
            }
        }
        if errors.is_empty() {
            return Ok(shots);
        }
        Err(errors
            .into_iter()
            .map(|(message, ids)| format!("shot {}: {message}", ids.join(", ")))
            .collect::<Vec<_>>()
            .join("\n"))
    }

    fn prepare_one(&self, e: &Entry, root: &Path) -> Result<Shot> {
        let path;
        let (source, base) = match &e.file {
            Some(s) if s.starts_with('@') => {
                (cli::preset_source(&s[1..])?.to_owned(), self.base.as_path())
            }
            Some(s) => {
                path = self.base.join(s);
                (file(&path)?, path.parent().unwrap())
            }
            None => (e.inline.clone(), self.base.as_path()),
        };
        let doc = Document::parse(&source)?.patch(&e.edits)?;
        let scene = Scene::compile(&doc, base)?;
        let fallback;
        let time = if let Some(time) = &e.at {
            if time.is_empty()
                || time.len() > 80
                || !time
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
                || !(0.0..=scene.duration).contains(&scene.time(time)?)
            {
                return Err(format!("invalid at={time}, use one time within the scene"));
            }
            time.as_str()
        } else if scene.marks.contains_key("hit") {
            "hit"
        } else {
            fallback = scene
                .layers
                .iter()
                .find(|l| l.visible)
                .map(|l| l.peak().min(scene.duration))
                .unwrap_or(0.)
                .to_string();
            &fallback
        };
        let body = if self.body.is_empty() {
            if scene.plate.is_none() && scene.layers.is_empty() && !scene.sounds.is_empty() {
                "pass proof\ninspect --size 384x256\n".to_owned()
            } else {
                let (w, h) = scene.size;
                let fit = |v: u32| ((v as f64 * 384. / w.max(h) as f64).round() as u32).max(16);
                format!("pass proof\nframe -a {time} --size {}x{}\n", fit(w), fit(h))
            }
        } else {
            if self.body.matches("{at}").count() * time.len() > 1_048_576 {
                return Err("expanded plan exceeds 1 MiB".into());
            }
            self.body.replace("{at}", time)
        };
        let dir = root.join("shots").join(&e.name);
        passes::prepare(&dir, &source, base, &e.edits, &body, true)?;
        let (snapshot, _) = passes::batch_cursor(&dir)?;
        let costs = estimate(&dir, &doc, &body)?;
        Ok(Shot {
            name: e.name.clone(),
            snapshot,
            costs,
        })
    }
}

// Look only at the prepared copy. A single asset across the entire plan
// excludes alternate paths retained in the worker's cache after an edit.
fn saved_glb(dir: &Path) -> Option<GlbFootprint> {
    let text = read(store::regular(&dir.join("snapshot.json")).ok()?).ok()?;
    let snapshot: Value = serde_json::from_str(&text).ok()?;
    let assets = snapshot["assets"].as_object()?;
    if assets.len() != 1 || snapshot.get("plates").is_some() {
        return None;
    }
    let asset = assets.values().next()?;
    let name = asset["name"].as_str()?;
    if !name.eq_ignore_ascii_case("0000.glb") {
        return None;
    }
    let folder = dir.join("assets");
    store::directory(&folder).ok()?;
    let file = store::regular(&folder.join(name)).ok()?;
    let len = file.metadata().ok()?.len();
    if len > MIB {
        return None;
    }
    let mut data = Vec::with_capacity(len as usize);
    file.take(len + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 != len || u64::from(crc32fast::hash(&data)) != asset["crc"].as_u64()? {
        return None;
    }
    GlbFootprint::estimate(&data)
}

fn media_bytes(
    s: &Scene,
    glb: Option<&GlbFootprint>,
    w: u32,
    h: u32,
    compare: bool,
    first_preview: bool,
) -> u64 {
    let layers = s.layers.iter().filter(|l| l.kind == Kind::Mesh).count();
    if layers == 0 {
        return if s.plate.is_some() || s.layers.iter().any(|l| l.path.is_some()) {
            96 * MIB
        } else {
            0
        };
    }
    let pixels = u64::from(w * h);
    let layers = layers.min(16) as u64;
    let studio = s
        .layers
        .iter()
        .any(|l| l.light.is_some() || (compare && l.kind == Kind::Light));
    let mut bytes = 96 * MIB;
    let mut faces = (250_000 * layers).min(500_000);
    if let Some(model) = glb {
        // Layers share a decoded asset but each projects its own faces.
        // Near clipping can produce two projected triangles per face.
        let projected = 2 * (model.triangles * layers).min(faces);
        let tiles = u64::from(w.div_ceil(32) * h.div_ceil(32));
        let raster = 216 * projected.next_power_of_two() + 8 * (projected * tiles).min(4_000_000);
        if first_preview && layers == 1 {
            faces = model.triangles;
            if model.bytes <= 16 * MIB && model.triangles <= 16_384 {
                bytes = 0;
            }
        }
        // A compact file can exceed the fallback even without a discount.
        bytes = bytes.max(model.bytes + raster);
    }
    // Each layer may contribute even behind a translucent foreground.
    // Match the renderer's last bounded Vec doublings, including up to four
    // distinct subpixel responses per hit at non-coplanar edges.
    let hits = (pixels * layers).min(9_000_000);
    let capacity = hits.next_power_of_two().min(9_000_000);
    bytes += 4 * pixels + 36 * capacity + layers * (160 << 10);
    if studio {
        bytes += 24 * capacity + layers * (128 << 10);
        bytes += 56 * (4 * hits).next_power_of_two().min(2_000_000);
        // Animated shadows can turn on mid-pass. Hard and soft lights share
        // the same posed triangles and one visibility tree per mesh.
        bytes += 36 * (2 * faces + 3 * layers);
    }
    // Retain the previous media allowance at megapixel sizes and above.
    bytes.max(96 * pixels.min(MIB))
}

// Estimates affect admission only. The normal plan validator and renderer own
// actual options, sample counts and dimensions. Recompute after gate edits.
fn estimate(dir: &Path, source: &Document, body: &str) -> Result<Vec<u64>> {
    let mut doc = source.clone();
    let mut costs = vec![];
    let mesh = source.rows.iter().any(|r| r.kind == "mesh");
    let glb = if mesh { saved_glb(dir) } else { None };
    let mut rendered = false;
    for raw in body.lines() {
        let words = split(raw)?;
        let Some(verb) = words.first() else { continue };
        match verb.as_str() {
            "input" => continue,
            "pass" => {
                rendered = false;
                costs.push(24 * MIB);
                continue;
            }
            "set" => {
                doc = doc.patch(&words[1..])?;
                if !mesh {
                    continue;
                }
            }
            _ => {}
        }
        let edits = words
            .windows(2)
            .filter(|w| matches!(w[0].as_str(), "-s" | "--set"))
            .map(|w| w[1].clone())
            .collect::<Vec<_>>();
        let s = Scene::compile(&doc.patch(&edits)?, Path::new("."))?;
        let explicit = words
            .windows(2)
            .find(|w| w[0] == "--size")
            .map(|w| scene::size(&w[1]))
            .transpose()?;
        let (w, h) = match verb.as_str() {
            // An edit-only pass also produces a fitted proof.
            "set" => (360, 360),
            "audio" | "check" => (360, 240),
            "atlas" if !edits.iter().any(|e| e.starts_with("scene.size=")) => {
                explicit.unwrap_or((192, 128))
            }
            _ => explicit.unwrap_or(s.size),
        };
        let masks = s.layers.iter().filter(|l| l.mask.is_some()).count() as u64;
        let flow = s
            .layers
            .iter()
            .filter(|l| matches!(l.kind, Kind::Fire | Kind::Smoke | Kind::Ink))
            .map(|l| (l.grid * l.grid) as u64 * 220)
            .sum::<u64>();
        let mut bytes = 16 * MIB + u64::from(w * h) * (96 + 4 * masks) + flow;
        if verb == "layers" {
            // A separate float RGBA bloom buffer, ZIP scanline batches,
            // manifest/receipt entries and the ordinary small PNG proof.
            bytes += 16 * u64::from(w) * u64::from(h) + 40 * MIB;
        }
        if matches!(verb.as_str(), "inspect" | "compare" | "sheet") {
            bytes += 40 * MIB;
        }
        if verb == "atlas" {
            // The last atlas row can have fewer than one row of empty
            // cells. Auto layout never exceeds frame_count columns.
            let flag = |key: &str| {
                words
                    .windows(2)
                    .find(|w| w[0] == key)
                    .and_then(|w| w[1].parse::<u64>().ok())
            };
            let border = 2 * flag("--padding").unwrap_or(1);
            let frames = u64::from(s.frame_count());
            let cells = frames + flag("--columns").unwrap_or(frames) - 1;
            let atlas = 4 * cells * (u64::from(w) + border) * (u64::from(h) + border);
            bytes += atlas.min(256 * MIB);
        }
        // The same relative file in another command directory can occupy a
        // second cache entry. Only discount the first standalone preview.
        let first_preview = !rendered
            && matches!(
                verb.as_str(),
                "frame" | "sheet" | "inspect" | "compare" | "set"
            );
        bytes += media_bytes(&s, glb.as_ref(), w, h, verb == "compare", first_preview);
        rendered |= verb != "set";
        if !s.sounds.is_empty()
            && matches!(
                verb.as_str(),
                "inspect" | "compare" | "audio" | "render" | "sequence" | "atlas" | "check"
            )
        {
            bytes += (s.duration.ceil() as u64) * 4 * MIB;
        }
        if let Some(c) = costs.last_mut() {
            *c = (*c).max(bytes);
        }
    }
    Ok(costs)
}

pub(super) fn revised_costs(dir: &Path, current: &str, edits: &[String]) -> Result<Vec<u64>> {
    let status = store::status(dir)?;
    let path = Path::new(status["scene"].as_str().ok_or("missing working scene")?);
    let doc = Document::parse(&file(path)?)?.patch(edits)?;
    let body = file(&dir.join("plan.txt"))?;
    let mut passes = 0;
    for (start, raw) in body.split_inclusive('\n').scan(0usize, |offset, raw| {
        let start = *offset;
        *offset += raw.len();
        Some((start, raw))
    }) {
        let words = split(raw)?;
        if words.first().is_some_and(|s| s == "pass") {
            if words[1] == current {
                let mut costs = vec![0; passes];
                costs.extend(estimate(dir, &doc, &body[start..])?);
                return Ok(costs);
            }
            passes += 1;
        }
    }
    Err("missing following pass".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn known_glb_cost_survives_checks_later_previews_exports_and_stacks() {
        // Instance 1,000 triangles 200 times. Only read the small snapshot,
        // never allocate or render the expanded mesh.
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let data = [0_f32, 0., 0., 1., 0., 0., 0., 1., 0.].repeat(1000);
        let len = (data.len() * 4) as u32;
        let mut header = serde_json::to_vec(&json!({
            "asset":{"version":"2.0"}, "buffers":[{"byteLength":len}],
            "bufferViews":[{"buffer":0,"byteLength":len}],
            "accessors":[{"bufferView":0,"componentType":5126,"count":3000,
                "type":"VEC3","min":[0,0,0],"max":[1,1,0]}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
            "nodes":vec![json!({"mesh":0}); 200],
            "scenes":[{"nodes":(0..200).collect::<Vec<_>>()}], "scene":0
        }))
        .unwrap();
        header.resize(header.len().next_multiple_of(4), b' ');
        let n = header.len() as u32;
        let mut glb = Vec::from(*b"glTF");
        glb.extend([2, 28 + n + len, n].into_iter().flat_map(u32::to_le_bytes));
        glb.extend(b"JSON");
        glb.extend(header);
        glb.extend(len.to_le_bytes());
        glb.extend(b"BIN\0");
        glb.extend(data.into_iter().flat_map(f32::to_le_bytes));
        std::fs::write(root.join("prop.glb"), glb).unwrap();

        let dir = root.join("shot");
        let source = "scene Studio size=384x256\nmesh prop path=prop.glb\n";
        let plan = "pass single\nframe\npass checked\ncheck\nframe\n\
                    pass repeated\nframe --size 64x64\nframe\npass export\nsequence\n";
        passes::prepare(&dir, source, root, &[], plan, true).unwrap();
        let costs = estimate(&dir, &Document::parse(source).unwrap(), plan).unwrap();
        let single = costs[0];
        assert!(single > 200 * MIB);
        assert!(costs[1] >= single, "check + frame: {costs:?}");
        assert!(costs[2] >= single, "successive frames: {costs:?}");
        assert!(costs[3] >= single, "sequence: {costs:?}");

        let stacked = Document::parse(&format!("{source}mesh copy path=prop.glb\n")).unwrap();
        let stacked = estimate(&dir, &stacked, "pass stack\nframe\n").unwrap()[0];
        // A second instance doubles the projected triangle buffer (+108 MiB).
        assert!(stacked >= single + 108 * MIB, "two layers: {stacked}");
    }
}
