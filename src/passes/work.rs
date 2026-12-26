//! One rename commits an entire command, including multi-file review bundles.
//! If the process dies before the cursor advances, resume verifies the receipt
//! and adopts the command without re-executing it.
use super::{Job, Result, disk, plan::Step};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};
use strikeframe::{
    render::Engine,
    scene::{Document, Scene},
};

#[derive(Serialize, Deserialize)]
struct Receipt {
    previous: u32,
    pass: usize,
    step: usize,
    files: BTreeMap<String, u32>,
}

fn inventory(root: &Path, dir: &Path, sync: bool, files: &mut BTreeMap<String, u32>) -> Result<()> {
    disk::directory(dir)?;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = path
            .strip_prefix(root)?
            .to_str()
            .ok_or("expected a UTF-8 filename")?;
        if name == "receipt.json" {
            continue;
        }
        if entry.file_type()?.is_dir() {
            inventory(root, &path, sync, files)?;
        } else {
            if sync {
                disk::file(&path)?.sync_all()?;
            }
            files.insert(name.into(), disk::checksum(&path)?);
        }
    }
    if sync {
        disk::sync(dir)?;
    }
    Ok(())
}

fn verify_command(dir: &Path, pass: usize, step: usize, previous: u32) -> Result<u32> {
    disk::directory(dir)?;
    let path = dir.join("receipt.json");
    let receipt: Receipt = disk::read_json(&path)?;
    if (receipt.pass, receipt.step, receipt.previous) != (pass, step, previous) {
        return Err(format!("{}: command history does not match the job", dir.display()).into());
    }
    let mut files = BTreeMap::new();
    inventory(dir, dir, false, &mut files)?;
    if receipt.files != files {
        let changed = receipt
            .files
            .keys()
            .chain(files.keys())
            .find(|k| receipt.files.get(*k) != files.get(*k))
            .unwrap();
        return Err(format!(
            "{}: committed artifact changed or missing. Restore it before continuing",
            dir.join(changed).display()
        )
        .into());
    }
    disk::checksum(&path)
}

// Keep ordinary command reports useful after moving the staging directory.
fn relative(value: &mut Value, dir: &Path) {
    match value {
        Value::Object(m) => m.values_mut().for_each(|v| relative(v, dir)),
        Value::Array(a) => a.iter_mut().for_each(|v| relative(v, dir)),
        Value::String(s) => {
            if let Ok(p) = Path::new(s).strip_prefix(dir) {
                *s = p.to_string_lossy().into_owned();
            }
        }
        _ => {}
    }
}

impl Job {
    pub fn verify_history(&self) -> Result<()> {
        self.snapshot.verify_assets(&self.root)?;
        let mut hash = self.state.snapshot;
        for (pi, pass) in self.passes.iter().enumerate().take(self.state.pass + 1) {
            hash = self.state.with_edits(pi, hash)?;
            let count = if pi == self.state.pass {
                self.state.step
            } else {
                pass.steps.len()
            };
            if count == 0 {
                continue;
            }
            let dir = self.root.join(pass.dir(pi));
            disk::directory(&dir)?;
            for (si, step) in pass.steps.iter().enumerate().take(count) {
                hash = verify_command(&dir.join(step.dir(si)), pi, si, hash)?;
            }
        }
        if self.state.chain != hash {
            return Err("committed receipts have changed".into());
        }
        Ok(())
    }

    pub fn perform(&mut self, engine: &mut Engine, doc: &Document, step: &Step) -> Result<bool> {
        let (pi, si) = (self.state.pass, self.state.step);
        let dir = self.pass_dir(pi);
        disk::ensure(&dir)?;
        let final_dir = dir.join(step.dir(si));
        let hash = if final_dir.try_exists()? {
            verify_command(&final_dir, pi, si, self.state.chain)?
        } else {
            let stage = dir.join(".pending");
            if stage.try_exists()? {
                disk::directory(&stage)?;
                fs::remove_dir_all(&stage)?;
            }
            fs::create_dir(&stage)?;
            let Some(mut result) = self.execute(engine, doc, step, &stage)? else {
                return Ok(false);
            };
            relative(&mut result, &stage);
            disk::write_json(&stage.join("result.json"), &result)?;
            let mut files = BTreeMap::new();
            inventory(&stage, &stage, true, &mut files)?;
            let receipt = Receipt {
                previous: self.state.chain,
                pass: pi,
                step: si,
                files,
            };
            let hash = disk::write_json(&stage.join("receipt.json"), &receipt)?;
            fs::rename(&stage, &final_dir)?;
            disk::sync(&dir)?;
            hash
        };
        self.state.chain = hash;
        self.state.step += 1;
        self.state.frames = 0;
        self.state.total = 0;
        self.save()?;
        Ok(true)
    }

    fn execute(
        &mut self,
        engine: &mut Engine,
        doc: &Document,
        step: &Step,
        stage: &Path,
    ) -> Result<Option<Value>> {
        let variant = step.variant(doc)?;
        let compiled = self.snapshot.rebase(&variant)?;
        let source = stage.join("scene.fx");
        fs::write(&source, compiled.text())?;
        if step.verb == "set" {
            return Ok(Some(json!({"set":step.edits})));
        }
        // A pass made entirely of temporary variants must still expose the
        // agreed scene, with the same relative paths as every command copy.
        let before = stage.join("before.fx");
        if step.verb == "compare" || (self.state.step == 0 && !step.edits.is_empty()) {
            fs::write(&before, self.snapshot.rebase(doc)?.text())?;
        }
        let out = step.out.as_ref().map(|name| stage.join(name));
        if step.verb == "layers" {
            // The HDR renderer owns its plate and assets. Release any large
            // working set from the previous display-space command first.
            engine.clear();
            return self.export_layers(step, step.layers(&compiled, out.as_deref().unwrap())?);
        }
        if step.uses_png_spool() {
            return self.export(
                engine,
                &Scene::compile(&compiled, stage)?,
                step,
                out.as_deref().unwrap(),
            );
        }

        let mut args = vec![step.verb.clone()];
        if step.verb == "compare" {
            args.push(before.to_string_lossy().into_owned());
        }
        args.push(source.to_string_lossy().into_owned());
        args.extend_from_slice(&step.flags);
        if step.proof {
            // Match the chosen camera and aspect without paying for a second
            // full-resolution render. Review labels stay outside the scene.
            let explicit = args.iter().position(|s| s == "--size");
            let (w, h) = if let Some(i) = explicit {
                strikeframe::scene::size(&args[i + 1])?
            } else {
                Scene::compile(&compiled, stage)?.size
            };
            let scale = 360.0 / w.max(h) as f32;
            let fit = |n| ((n as f32 * scale).round() as u32).max(16);
            let size = format!("{}x{}", fit(w), fit(h));
            if let Some(i) = explicit {
                args[i + 1] = size;
            } else {
                args.extend(["--size".into(), size]);
            }
        }
        if let Some(out) = out {
            args.extend(["--out".into(), out.to_string_lossy().into_owned()]);
        }
        if let Some(name) = &step.stems {
            args.extend([
                "--stems".into(),
                stage.join(name).to_string_lossy().into_owned(),
            ]);
        }
        Ok(Some(crate::cli::execute_work(engine, &args)?))
    }
}
