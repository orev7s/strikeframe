//! Flatten local scenes once. The ordinary parser and compiler remain the
//! authority on both the source documents and the finished timeline.
mod assets;
mod stamp;

use super::{Shot, guide, output};
use crate::passes;
use assets::Assets;
use clap::Args;
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use strikeframe::scene::{self, Document, Result, Scene};

pub(super) const HELP: &str = r#"Examples
  fx assemble "my shot.fx" -o kit
  fx assemble cut=@strike ice@36f=@frost -o pair
  fx assemble cut=studio/shots/strike ice@36f=studio/shots/frost -o keepers
  fx check pair/scene.fx --ids --audio
  fx frame pair/scene.fx -a ice_hit -o contact.png
  fx patch pair/scene.fx ice.at=24f -o pair/earlier.fx

A single FILE, @preset or waiting/done job folder keeps its IDs.
Use a fresh directory outside any job or batch. For a timeline, name every
input NAME[@START]=FILE. START is absolute (s, ms or frames), default 0.
Move the ice group with ice.at or retime its linked hit with ice_hit.at.
Prefix literal filenames containing = or starting with @ with ./.

Use 1..32 inputs at one fps. First input sets size, background and bloom.
Only the first input can have a plate, at zero and spanning the timeline.
Copy referenced local assets, including muted samples. Move the whole
directory together. No render. Check audio tails with fx check --audio."#;

#[derive(Args)]
pub(super) struct Assemble {
    /// One scene, or named scenes such as cut=@strike "ice@1s=ice shot.fx"
    #[arg(required = true, value_name = "INPUT")]
    inputs: Vec<String>,
    /// Fresh directory for scene.fx and any referenced media
    #[arg(short, long, value_name = "DIR")]
    out: PathBuf,
}

struct Member<'a> {
    name: &'a str,
    start: &'a str,
    file: &'a str,
}

impl<'a> Member<'a> {
    fn parse(input: &'a str, single: bool) -> Result<Self> {
        // A directory component before '=' always means a literal path.
        let Some((label, file)) = input
            .split_once('=')
            .filter(|(left, _)| !left.contains(['/', '\\']))
        else {
            if !single {
                return Err("name each input, e.g. cut=@strike ice@36f=@frost".into());
            }
            return Ok(Self {
                name: "",
                start: "0",
                file: input,
            });
        };
        let (name, start) = label.split_once('@').unwrap_or((label, "0"));
        if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || name.len() > 64
            || matches!(name, "scene" | "end")
        {
            return Err(format!(
                "invalid group '{name}'. Use an ID or prefix a literal path with ./"
            ));
        }
        Ok(Self { name, start, file })
    }

    fn read(&self, guards: &mut Vec<fs::File>) -> Result<Shot> {
        let path = Path::new(self.file);
        if let Some(preset) = self.file.strip_prefix('@') {
            return Shot::compile(path, &Document::parse(guide::preset(preset)?)?, &[]);
        }
        if path.is_dir() {
            return job_scene(path, guards).map_err(|e| output::at(path, e));
        }
        if path == Path::new("-") || !path.is_file() {
            return Err(output::at(
                path,
                "expected a regular local scene or @preset",
            ));
        }
        Shot::read(path, &[])
    }
}

// Follow the committed working scene reported by fx status, never an input
// snapshot or a one-off preview override. Hold a read lock through copying.
fn job_scene(path: &Path, guards: &mut Vec<fs::File>) -> Result<Shot> {
    let dir = path.canonicalize().map_err(|e| e.to_string())?;
    // Status upgrades legacy jobs by creating a control file. Assembly must
    // never perform that upgrade, even when the job is otherwise readable.
    for file in ["lock", "control"] {
        if !dir.join(file).symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err(
                "expected an fx job with lock and control files, or use its scene file".into(),
            );
        }
    }
    let guard = fs::File::open(dir.join("lock")).map_err(|e| e.to_string())?;
    guard
        .try_lock_shared()
        .map_err(|_| "expected an idle job")?;
    let status = passes::Command::Status { dir: dir.clone() }.run()?;
    if !matches!(status["state"].as_str(), Some("waiting" | "done")) {
        return Err("expected a waiting or done job".into());
    }
    let file = Path::new(status["scene"].as_str().ok_or("job has no working scene")?);
    if !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("missing working scene or expected a regular file".into());
    }
    let (snapshot, edits) = passes::batch_cursor(&dir)?;
    let crc = passes::batch_file_crc(
        &dir,
        snapshot,
        edits.iter().map(|(&n, v)| (n, v)),
        status["pass"].as_str().ok_or("job has no pass")?,
        status["state"] == "done",
        file,
    )
    .map_err(|e| e.to_string())?;
    let shot = Shot::read(file, &[])?;
    if crc32fast::hash(shot.doc.text().as_bytes()) != crc {
        return Err("committed scene changed. Restore the job before assembling".into());
    }
    guards.push(guard);
    Ok(shot)
}

fn fresh(path: &Path) -> Result<()> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound && path.file_name().is_some() => (),
        Err(e) => return Err(output::at(path, e)),
        Ok(_) => return Err(output::at(path, "choose a fresh directory")),
    }
    // Resolve the closest real parent before creating any new directories.
    // Also protect jobs when the input was an explicit scene.fx path.
    let mut dir = output::parent(path);
    while !dir.try_exists().map_err(|e| output::at(dir, e))? {
        if dir.file_name().is_none() {
            return Err(output::at(dir, "resolve .. before creating directories"));
        }
        dir = output::parent(dir);
    }
    let base = dir.canonicalize().map_err(|e| output::at(dir, e))?;
    if base.ancestors().any(|p| {
        p.join("lock").is_file()
            && (p.join("snapshot.json").is_file() || p.join("batch.json").is_file())
    }) {
        return Err(output::at(
            path,
            "choose a destination outside any job or batch",
        ));
    }
    Ok(())
}

impl Assemble {
    pub(super) fn run(self) -> Result<Value> {
        fresh(&self.out)?;
        if self.inputs.len() > 32 {
            return Err("assemble accepts up to 32 inputs".into());
        }
        let mut groups = Vec::new();
        let mut hits = Vec::new();
        let mut changes = json!({});
        let mut assets = Assets::default();
        let mut guards = Vec::new();
        let mut body = String::new();
        let mut header = None;
        let mut first: Option<Scene> = None;
        let mut duration = 0f32;
        for input in &self.inputs {
            let member = Member::parse(input, self.inputs.len() == 1)?;
            let name = member.name;
            let shot = member.read(&mut guards)?;
            let s = &shot.scene;
            let start = scene::seconds(member.start, s.fps)?;
            if start < 0. {
                return Err(format!("{name}: start must be nonnegative"));
            }
            if s.plate.is_some() && (first.is_some() || start != 0.) {
                return Err("only the first input may have a plate, at zero".into());
            }
            if let Some(base) = &first {
                if s.fps != base.fps {
                    return Err(format!(
                        "{name}: expected {} fps, got {}. Match scene.fps first",
                        base.fps, s.fps
                    ));
                }
                let different: Vec<_> = [
                    ("size", s.size != base.size),
                    ("bg", s.bg != base.bg),
                    ("bloom", s.bloom != base.bloom),
                ]
                .into_iter()
                .filter_map(|(key, diff)| diff.then_some(key))
                .collect();
                if !different.is_empty() {
                    changes[name] = json!(different);
                }
            }
            // Use the same frame-boundary rounding as marks in the compiler.
            duration = duration.max(s.time(&format!("end+{}", start.abs()))?);
            if duration > 60. {
                return Err(format!("{name}: timeline would exceed 60s"));
            }
            if !name.is_empty() {
                if groups.contains(&name) {
                    return Err(format!("duplicate group '{name}'"));
                }
                groups.push(name);
            }
            if s.marks.contains_key("hit") {
                hits.push(member.id("hit"));
            }
            member.stamp(&shot, &mut assets, &mut header, &mut body)?;
            if first.is_none() {
                first = Some(shot.scene);
            }
        }
        let mut header = header.ok_or("assemble needs a scene")?;
        if first.is_some_and(|s| s.plate.is_some() && s.duration != duration) {
            return Err("keep the plate duration unchanged. Fit all other scenes inside it".into());
        }
        if !groups.is_empty() {
            header.args.insert("dur".into(), format!("{duration}s"));
        }
        let text = format!("{}\n{body}", header.format_line());
        let doc = Document::parse(&text)?;
        let scene = Scene::compile(&doc, &self.out)?;
        let mut reply = json!({
            "scene": self.out.join("scene.fx"), "duration": duration, "fps": scene.fps,
            "visuals": scene.layers.len(), "sounds": scene.sounds.len(),
            "assets": assets.count(), "hits": hits,
        });
        if !changes.as_object().unwrap().is_empty() {
            reply["view_from"] = json!(groups[0]);
            reply["overrides"] = changes;
        }
        if !groups.is_empty() {
            reply["groups"] = json!(groups);
        }
        if !scene.warnings.is_empty() {
            reply["warnings"] = json!(scene.warnings);
        }
        let stage = output::Staging::new(&self.out)?;
        assets.write(stage.path(), &scene)?;
        let path = stage.path().join("scene.fx");
        fs::write(&path, text).map_err(|e| output::at(&path, e))?;
        fresh(&self.out)?;
        stage.publish(&self.out)?;
        Ok(reply)
    }
}
