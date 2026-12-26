//! Resolve paths from the declaring file, assign neutral names and copy
//! only validated local media. No source path components become output names.
use super::{Path, PathBuf, Result, Scene, fs, io, output};
use output::at;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{BufReader, Read},
};
use strikeframe::{
    render::{asset_info, checked_plate_png},
    scene::{Kind, MAX_PLATE_BYTES},
};

#[derive(Default)]
pub(super) struct Assets {
    files: Vec<(PathBuf, String, u64)>,
    names: HashMap<PathBuf, String>,
    bytes: u64,
}

impl Assets {
    pub(super) fn count(&self) -> usize {
        self.files.len()
    }

    pub(super) fn register(&mut self, scene: &Scene, kind: &str, raw: &str) -> Result<String> {
        if kind == "plate"
            && let Some(plate) = &scene.plate
            && plate.frames.is_some()
        {
            plate.preflight(&scene.base)?;
            for (i, path) in plate.indices().zip(plate.files(&scene.base)) {
                self.add(path, format!("assets/plate/{i:05}.png"))?;
            }
            return Ok("assets/plate".into());
        }
        let source = scene.base.join(raw);
        let ext = output::extension(&source);
        if !matches!(
            (kind, ext.as_str()),
            ("mesh", "glb" | "obj") | ("plate" | "sprite", "png") | ("sfx", "wav")
        ) {
            return Err(at(
                &source,
                "assemble needs .png, .obj, .glb or .wav matching the row",
            ));
        }
        if source.is_symlink() {
            return Err(at(&source, "expected a regular file, not a symlink"));
        }
        let path = source.canonicalize().map_err(|e| at(&source, e))?;
        if let Some(name) = self.names.get(&path) {
            return Ok(name.clone());
        }
        let name = format!("assets/{:04}.{ext}", self.names.len());
        self.add(source, name.clone())?;
        self.names.insert(path, name.clone());
        Ok(name)
    }

    fn add(&mut self, source: PathBuf, name: String) -> Result<()> {
        let limit = match output::extension(&source).as_str() {
            "wav" => 256,
            "png" => 64,
            _ => 32,
        };
        let meta = source.symlink_metadata().map_err(|e| at(&source, e))?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > limit << 20 {
            return Err(at(
                &source,
                format!("expected a regular file up to {limit} MiB"),
            ));
        }
        self.bytes += meta.len();
        if self.bytes > MAX_PLATE_BYTES {
            return Err("assembled assets exceed 4 GiB".into());
        }
        self.files.push((source, name, meta.len()));
        Ok(())
    }

    pub(super) fn write(&self, dir: &Path, scene: &Scene) -> Result<()> {
        let mut models = HashMap::new();
        for (source, name, expected) in &self.files {
            let dest = dir.join(name);
            let folder = output::parent(&dest);
            fs::create_dir_all(folder).map_err(|e| at(folder, e))?;
            let mut out = File::create_new(&dest).map_err(|e| at(&dest, e))?;
            let file = File::open(source).map_err(|e| at(source, e))?;
            let n = io::copy(&mut file.take(expected + 1), &mut out).map_err(|e| at(source, e))?;
            if n != *expected {
                return Err(at(source, "asset size changed while copying"));
            }
            drop(out);
            match output::extension(&dest).as_str() {
                "wav" => wav(&dest).map_err(|e| at(source, e))?,
                "png" => {
                    if scene
                        .plate
                        .as_ref()
                        .is_some_and(|p| name == &p.path || name.starts_with("assets/plate/"))
                    {
                        checked_plate_png(&dest).map_err(|e| at(source, e))?;
                    } else {
                        sprite(&dest).map_err(|e| at(source, e))?;
                    }
                }
                _ => {
                    let info = asset_info(&dest).map_err(|e| at(source, e))?;
                    let clips = info["clips"].as_array().map_or(&[][..], Vec::as_slice);
                    for layer in scene
                        .layers
                        .iter()
                        .filter(|l| l.path.as_ref() == Some(name))
                    {
                        layer
                            .mesh_clip(clips.iter().map(|clip| clip["name"].as_str()))
                            .map_err(|e| at(source, e))?;
                    }
                    models.insert(
                        name.as_str(),
                        (
                            info["triangles"].as_u64().unwrap(),
                            info["textures"]["decoded_bytes"].as_u64().unwrap_or(0),
                        ),
                    );
                }
            }
        }
        // A conservative overlap check. Opacity and radius may vary within
        // each shutter sample, so reserve the full active interval.
        let layers: Vec<_> = scene
            .layers
            .iter()
            .filter(|l| l.kind == Kind::Mesh && l.visible && l.force > 0.)
            .collect();
        for onset in &layers {
            let (mut count, mut faces, mut textures) = (0, 0, 0);
            let mut seen = HashSet::new();
            for layer in layers
                .iter()
                .filter(|l| l.start <= onset.start && onset.start < l.end())
            {
                let name = layer.path.as_deref().ok_or("mesh needs a path")?;
                let (n, bytes) = models.get(name).ok_or("missing mesh asset")?;
                count += 1;
                faces += n;
                if seen.insert(name) {
                    textures += bytes;
                }
            }
            if count > 16 || faces > 500_000 || textures > 128 << 20 {
                return Err(format!(
                    "{}: overlapping meshes exceed 16 layers, 500000 triangles or 128 MiB decoded textures",
                    onset.id
                ));
            }
        }
        Ok(())
    }
}

fn sprite(path: &Path) -> Result<()> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let (w, h) = reader.info().size();
    if w > 8192 || h > 8192 || w * h > 16_777_216 || reader.info().animation_control.is_some() {
        return Err("sprite needs a still PNG up to 8192 per axis and 16 MP".into());
    }
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("PNG too large")?];
    reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    reader.finish().map_err(|e| e.to_string())
}

fn wav(path: &Path) -> Result<()> {
    use hound::{SampleFormat, WavReader};
    let mut reader = WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    if !(1..=2).contains(&spec.channels)
        || !(1..=384000).contains(&spec.sample_rate)
        || !matches!(
            (spec.sample_format, spec.bits_per_sample),
            (SampleFormat::Int, 8 | 16 | 24 | 32) | (SampleFormat::Float, 32)
        )
    {
        return Err("expected a mono or stereo PCM or float WAV up to 384 kHz".into());
    }
    let count = reader.len() as usize;
    let valid = match spec.sample_format {
        SampleFormat::Int => reader.samples::<i32>().take_while(|v| v.is_ok()).count(),
        SampleFormat::Float => reader
            .samples::<f32>()
            .take_while(|v| v.as_ref().is_ok_and(|x| x.abs() <= 1e6))
            .count(),
    };
    if count == 0 || valid != count {
        return Err("empty, invalid or truncated WAV".into());
    }
    Ok(())
}
