use super::{
    args::{Camera, Write},
    output::{self, at, parent},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};
use strikeframe::{
    render::View,
    scene::{self, Backdrop, Document, Result, Scene},
};

pub(super) struct Shot {
    pub path: PathBuf,
    pub doc: Document,
    pub scene: Scene,
    // An override can select a different directory or a subset of the input.
    // Keep the file's plate and the session's active plate safe from --force.
    input_plates: Vec<scene::Plate>,
}

impl Shot {
    pub fn read(path: &Path, edits: &[String]) -> Result<Self> {
        let mut text = String::new();
        let source: Box<dyn Read> = if path == Path::new("-") {
            Box::new(io::stdin().lock())
        } else {
            Box::new(File::open(path).map_err(|e| at(path, e))?)
        };
        source
            .take(1_048_577)
            .read_to_string(&mut text)
            .map_err(|e| at(path, e))?;
        let doc = Document::parse(&text).map_err(|e| at(path, e))?;
        let mut shot = Self::compile(path, &doc, edits)?;
        // An edit is allowed to repair an invalid scene.
        if !edits.is_empty()
            && doc.rows.iter().any(|r| r.kind == "plate")
            && let Ok(original) = Scene::compile(&doc, parent(path))
        {
            shot.input_plates.extend(original.plate);
        }
        Ok(shot)
    }

    pub fn compile(path: &Path, doc: &Document, edits: &[String]) -> Result<Self> {
        let mut keys = HashSet::new();
        for edit in edits {
            if let Some((key, _)) = edit.split_once('=')
                && !keys.insert(key)
            {
                return Err(format!(
                    "duplicate edit '{key}'. Set each value once per command"
                ));
            }
        }
        let doc = doc.patch(edits).map_err(|e| at(path, e))?;
        let scene = Scene::compile(&doc, parent(path)).map_err(|e| at(path, e))?;
        Ok(Self {
            path: path.to_owned(),
            doc,
            scene,
            input_plates: Vec::new(),
        })
    }

    pub fn variant(&self, edits: &[String]) -> Result<Self> {
        let mut shot = Self::compile(&self.path, &self.doc, edits)?;
        shot.input_plates.extend(self.input_plates.first().cloned());
        shot.input_plates.extend(self.scene.plate.clone());
        Ok(shot)
    }

    fn asset_paths<'a>(&'a self, base: &'a Path) -> impl Iterator<Item = PathBuf> + 'a {
        self.scene
            .layers
            .iter()
            .filter_map(|l| l.path.as_ref())
            .chain(self.scene.sounds.iter().filter_map(|c| c.path.as_ref()))
            .map(move |p| base.join(p))
            .chain(self.scene.plate.iter().flat_map(move |p| p.files(base)))
    }

    fn protected_assets(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.asset_paths(&self.scene.base).chain(
            self.input_plates
                .iter()
                .filter(|p| {
                    !self.scene.plate.as_ref().is_some_and(|active| {
                        active.path == p.path
                            && active.first == p.first
                            && active.frames == p.frames
                    })
                })
                .flat_map(|p| p.files(&self.scene.base)),
        )
    }

    pub fn inputs(&self) -> Vec<PathBuf> {
        self.protected_assets()
            .chain(std::iter::once(self.path.clone()))
            .collect()
    }

    fn check_assets(&self, base: &Path) -> Result<()> {
        if let Some(p) = &self.scene.plate {
            p.checked(base)?;
        }
        let mut inspected = HashMap::new();
        for layer in &self.scene.layers {
            if layer.kind == scene::Kind::Mesh
                && let Some(name) = &layer.path
            {
                let info = match inspected.entry(name) {
                    Entry::Occupied(e) => e.into_mut(),
                    Entry::Vacant(e) => e.insert(
                        strikeframe::render::asset_info(&base.join(name))
                            .map_err(|e| format!("{}: {e}", layer.id))?,
                    ),
                };
                let clips = info["clips"].as_array().map_or(&[][..], Vec::as_slice);
                layer
                    .mesh_clip(clips.iter().map(|clip| clip["name"].as_str()))
                    .map_err(|e| format!("{} ({name}): {e}", layer.id))?;
            }
        }
        for path in self.asset_paths(base) {
            if !path.is_file() {
                return Err(at(
                    &path,
                    "referenced asset missing or not a regular file. Resolve paths relative to the scene",
                ));
            }
        }
        Ok(())
    }

    pub fn check(&self) -> Result<Value> {
        self.check_assets(&self.scene.base)?;
        Ok(self.scene.summary())
    }

    pub fn write(&self, dest: &Write) -> Result<Value> {
        let mut protect: Vec<_> = self.protected_assets().collect();
        let path = if dest.in_place {
            if self.path == Path::new("-") {
                return Err("cannot patch stdin in place. Use -o FILE.fx".into());
            }
            &self.path
        } else {
            protect.push(self.path.clone());
            dest.out.as_ref().ok_or("use -o FILE.fx or --in-place")?
        };
        self.check_assets(parent(path))?;
        if parent(path) != self.scene.base {
            protect.extend(self.asset_paths(parent(path)));
        }
        output::save(
            path,
            &self.doc.text(),
            dest.in_place || dest.force,
            &protect,
        )?;
        Ok(json!({"out":path,"warnings":self.scene.warnings}))
    }

    pub fn time(&self, mark: &str) -> Result<f32> {
        let t = self
            .scene
            .time(mark)
            .map_err(|e| format!("--at {mark}: {e}"))?;
        if !(0.0..=self.scene.duration).contains(&t) {
            return Err(format!(
                "--at {mark} is outside 0..{}s",
                self.scene.duration
            ));
        }
        Ok(t)
    }

    pub fn default_time(&self) -> f32 {
        let s = &self.scene;
        s.marks
            .get("hit")
            .copied()
            .filter(|t| (0.0..=s.duration).contains(t))
            .or_else(|| {
                s.layers
                    .iter()
                    .find(|l| l.visible)
                    .map(|l| l.peak().min(s.duration))
            })
            .unwrap_or(0.)
    }
}

impl Camera {
    pub fn view(&self, s: &Scene, atlas: bool, edits: &[String]) -> Result<View> {
        let mut view = View::new(s);
        let changed = |name: &str| edits.iter().any(|e| e.starts_with(name));
        if self.size.is_some() && changed("scene.size=") {
            return Err("choose --size or -s scene.size=, not both".into());
        }
        if (self.transparent || atlas) && changed("scene.bg=") {
            return Err("transparent output conflicts with -s scene.bg=".into());
        }
        if let Some(size) = &self.size {
            view.size = scene::size(size)?;
        } else if atlas && !changed("scene.size=") {
            view.size = (192, 128);
        }
        if self.transparent || atlas {
            view.bg = Backdrop::Clear;
        }
        view.reverse = self.reverse;
        view.samples = self.samples;
        view.shutter = self.shutter;
        view.validate()?;
        Ok(view)
    }
}
