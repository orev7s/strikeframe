//! The pipe carries counts and paths. Detailed, ordered per-shot outcomes
//! live next to the combined PNG, including the working scenes and master WAVs.
use super::{Batch, Phase, Result, board, store};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Serialize, Deserialize)]
pub(super) struct Summary {
    pass: String,
    pub selected: usize,
    pub completed: usize,
    failed: usize,
    jobs: usize,
    peak: usize,
    elapsed_ms: u64,
    preview: String,
    report: String,
    report_crc: u32,
    preview_crc: u32,
    memory_limited: bool,
    error: Option<String>,
}

fn checksum(path: &Path) -> Result<u32> {
    let mut f = store::regular(path)?;
    let mut hash = crc32fast::Hasher::new();
    let mut buf = [0; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(hash.finalize());
        }
        hash.update(&buf[..n]);
    }
}

impl Summary {
    pub fn errors(&self) -> Option<String> {
        self.error.clone()
    }
    pub fn verify(&self, root: &Path) -> Result<()> {
        if checksum(&root.join(&self.report))? != self.report_crc
            || checksum(&root.join(&self.preview))? != self.preview_crc
        {
            return Err(
                "batch report or board changed. Restore the original files before approval".into(),
            );
        }
        Ok(())
    }
}

fn tile_path(item: &Value) -> Option<PathBuf> {
    let preview = PathBuf::from(item["preview"].as_str()?);
    if preview.file_name().is_some_and(|n| n == "sheet.png")
        && let Some(review) = item["review"].as_str()
        && let Some(dir) = item["dir"].as_str()
        && Path::new(dir).join(review).parent() == preview.parent()
    {
        // Explicit sample times make inspect draw a visual timeline even for
        // pure audio. Consult the actual reviewed variant, including temporary
        // edits. A quiet moment in a visual or plate shot is still a picture.
        let sound = preview.with_file_name("sound.png");
        if sound.is_file()
            && let Ok(file) = store::regular(&Path::new(dir).join(review))
            && let Ok(data) = serde_json::from_reader::<_, Value>(std::io::BufReader::new(file))
            && data["scene"]["visuals"] == 0
            && data["scene"]["plate"].is_null()
            && data["scene"]["sounds"].as_u64().is_some_and(|n| n > 0)
        {
            return Some(sound);
        }
        let peak = preview.with_file_name("peak.png");
        if peak.is_file() {
            return Some(peak);
        }
    }
    Some(preview)
}

impl Batch {
    pub(super) fn record(
        &self,
        root: &Path,
        mut items: Vec<Value>,
        jobs: usize,
        peak: usize,
        start: Instant,
        memory_limited: bool,
    ) -> Result<Summary> {
        let pass = self.current();
        let shots = self.active();
        let finishing = self.decisions.len() == self.passes.len();
        let mut completed = 0;
        let mut failed = 0;
        let mut error = None;
        let mut tiles = vec![];
        for (s, v) in shots.iter().zip(&mut items) {
            let state = v["state"].as_str().unwrap_or("failed").to_owned();
            let ready = matches!(state.as_str(), "done" | "waiting");
            if ready {
                completed += 1;
            }
            if state == "failed" {
                failed += 1;
                let message = v["error"].as_str().unwrap_or("job failed");
                error.get_or_insert_with(|| format!("shot '{}': {message}", s.name));
            }
            let preview = if ready { tile_path(v) } else { None };
            tiles.push(board::Tile {
                name: s.name.clone(),
                preview: preview.clone(),
                state,
            });
            v["name"] = json!(s.name);
            v["job"] = json!(s.dir(root));
            v["tile"] = json!(preview);
            v.as_object_mut().unwrap().remove("approve");
            v.as_object_mut().unwrap().remove("resume");
            // Reports travel with the batch. Child artifact paths continue to
            // resolve against the individual pass directory as in fx status.
            for key in ["dir", "job", "scene", "preview", "tile", "spool"] {
                if let Some(path) = v[key].as_str() {
                    v[key] = json!(Path::new(path).strip_prefix(root)?);
                }
            }
        }

        let suffix = if completed != shots.len() {
            "-partial"
        } else if finishing {
            "-accepted"
        } else {
            ""
        };
        let index = (self.decisions.len() + 1).min(self.passes.len());
        let basename = format!("{index:03}-{pass}{suffix}");
        let report = format!("{basename}.json");
        let mut preview = format!("{basename}.png");
        let mut summary = Summary {
            pass: pass.into(),
            selected: shots.len(),
            completed,
            failed,
            jobs,
            peak,
            elapsed_ms: 0,
            preview: preview.clone(),
            report,
            report_crc: 0,
            preview_crc: 0,
            memory_limited,
            error,
        };
        if finishing
            && completed == shots.len()
            && let Some(previous) = &self.last
            && previous.completed == previous.selected
        {
            previous.verify(root)?;
            summary.peak = previous.peak;
            summary.jobs = previous.jobs.min(shots.len());
            summary.memory_limited = previous.memory_limited && summary.jobs < shots.len();
            summary.elapsed_ms = previous.elapsed_ms;
            let proof: Value =
                serde_json::from_reader(store::regular(&root.join(&previous.report))?)?;
            for item in &mut items {
                if let Some(row) = proof["shots"]
                    .as_array()
                    .and_then(|a| a.iter().find(|r| r["name"] == item["name"]))
                {
                    // Final acceptance verifies receipts. Keep timings from
                    // the actual pass in the accepted index.
                    item["elapsed_us"] = row["elapsed_us"].clone();
                    item["start_us"] = row["start_us"].clone();
                }
            }
            if previous.selected == shots.len() {
                preview = previous.preview.clone();
            } else {
                // An accepted subset can contain shots that ran sequentially
                // even when the whole pass had many simultaneous workers.
                let spans = items
                    .iter()
                    .map(|v| {
                        let start = v["start_us"].as_u64().unwrap_or_default();
                        (
                            start,
                            start + v["elapsed_us"].as_u64().unwrap_or_default().max(1),
                        )
                    })
                    .collect::<Vec<_>>();
                summary.peak = spans
                    .iter()
                    .map(|(t, _)| spans.iter().filter(|(a, b)| a <= t && t < b).count())
                    .max()
                    .unwrap_or_default()
                    .min(previous.peak);
            }
        }
        if preview == summary.preview {
            let temp = tempfile::Builder::new()
                .suffix(".png")
                .tempfile_in(root)?
                .into_temp_path();
            board::write(&temp, pass, &tiles)?;
            // The PNG writer atomically replaces its destination.
            store::regular(&temp)?.sync_all()?;
            temp.persist(root.join(&preview))?;
            store::sync(root)?;
        }
        summary.preview = preview;
        summary.preview_crc = checksum(&root.join(&summary.preview))?;
        summary.elapsed_ms += start.elapsed().as_millis() as u64;
        let data = json!({"pass":pass,"preview":summary.preview,"selected":summary.selected,
            "completed":summary.completed,"failed":summary.failed,"jobs":summary.jobs,"peak":summary.peak,
            "elapsed_ms":summary.elapsed_ms,"decisions":self.decisions,"shots":items});
        let data = serde_json::to_vec(&data)?;
        summary.report_crc = crc32fast::hash(&data);
        store::publish(&root.join(&summary.report), &data)?;
        Ok(summary)
    }

    pub(super) fn summary(&self, root: &Path, busy: bool, stopping: bool, live: bool) -> Value {
        let mut out = json!({"shots":self.shots.len(),"selected":self.active().len(),"completed":0,"failed":0});
        if let Some(s) = &self.last {
            out["pass"] = json!(s.pass);
            out["preview"] = json!(root.join(&s.preview));
            out["report"] = json!(root.join(&s.report));
            if self.phase != Phase::Work || (s.pass == self.current() && !busy) {
                out["jobs"] = json!(s.jobs);
                out["peak"] = json!(s.peak);
                out["elapsed_ms"] = json!(s.elapsed_ms);
                out["completed"] = json!(s.completed);
                out["failed"] = json!(s.failed);
                if s.memory_limited {
                    out["limit"] = json!("1 GiB estimated active memory");
                }
            }
        }
        let mut state = match self.phase {
            Phase::Done => "done",
            _ if stopping => "stopping",
            Phase::Waiting => "waiting",
            Phase::Work if !busy && self.last.as_ref().is_some_and(|s| s.failed > 0) => "failed",
            _ if !busy => "paused",
            Phase::Delay(_) | Phase::Announce if self.delay_ms > 0 => "delay",
            _ => "running",
        };
        let index = self.decisions.len() + usize::from(self.phase != Phase::Work);
        if let Some(name) = self.passes.get(index) {
            out["next"] = json!(name);
        }
        if self.phase == Phase::Work && live {
            let (mut completed, mut active, mut failed) = (0, 0, 0);
            let mut frames = 0;
            let last = self.decisions.len() == self.passes.len();
            for s in self.active() {
                let Ok(child) = store::status(&s.dir(root)) else {
                    failed += 1;
                    continue;
                };
                match child["state"].as_str() {
                    Some("waiting") if !last && child["pass"] == self.current() => completed += 1,
                    Some("done") if last => completed += 1,
                    Some("running" | "stopping") => active += 1,
                    Some("failed") => failed += 1,
                    _ => {}
                }
                frames += child["frames"].as_u64().unwrap_or_default();
            }
            out["active"] = json!(active);
            out["completed"] = json!(completed);
            if frames > 0 {
                out["frames"] = json!(frames);
            }
            if failed > 0 {
                out["failed"] = json!(failed);
                if !busy {
                    state = "failed";
                }
            }
        }
        let dir = root.to_string_lossy().replace('\'', "'\"'\"'");
        out["state"] = json!(state);
        if state == "waiting" {
            out["approve"] = json!(format!("fx batch approve '{dir}' {}", self.current()));
        } else if matches!(state, "failed" | "paused") {
            out["resume"] = json!(format!("fx batch resume '{dir}'"));
        }
        out
    }
}
