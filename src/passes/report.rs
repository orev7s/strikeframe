//! An index for the last published pass. Keep the working scene distinct
//! from one-off variants and leave detailed metrics in the command reports.
use super::{Activity, Job, Phase, Result, disk};
use serde_json::{Value, json};
use std::path::PathBuf;

fn levels(out: &mut Value, data: &Value) {
    if let Some(db) = data["peak_db"].as_f64() {
        out["peak_db"] = json!((db * 100.0).round() / 100.0);
    }
    for key in [
        "limited_frames",
        "pre_limit_clipped_frames",
        "clipped_frames",
    ] {
        if data[key].as_u64().is_some_and(|n| n > 0) {
            out[key] = data[key].clone();
        } else {
            out.as_object_mut().unwrap().remove(key);
        }
    }
    if data["truncated"].as_array().is_some_and(|a| !a.is_empty()) {
        out["truncated"] = data["truncated"].clone();
    } else {
        out.as_object_mut().unwrap().remove("truncated");
    }
}

impl Job {
    pub(super) fn report(&self, activity: Activity) -> Result<Value> {
        let s = &self.state;
        let state = match s.phase {
            Phase::Waiting => "waiting",
            Phase::Done => "done",
            _ if activity == Activity::Idle && s.error.is_some() => "failed",
            _ if activity == Activity::Idle => "paused",
            _ if activity == Activity::Stopping => "stopping",
            Phase::Announce | Phase::Delay(_) if self.snapshot.delay_ms > 0 => "delay",
            _ => "running",
        };
        let mut out = json!({"state":state});
        if let Some(pi) = s.pass.checked_sub(1) {
            let pass = &self.passes[pi];
            let dir = self.pass_dir(pi);
            let mut artifacts = vec![];
            for (si, step) in pass.steps.iter().enumerate() {
                let rel = PathBuf::from(step.dir(si));
                let sub = dir.join(&rel);
                if step.verb == "set" || step.edits.is_empty() {
                    out["scene"] = json!(sub.join("scene.fx"));
                } else if sub.join("before.fx").is_file() {
                    out["scene"] = json!(sub.join("before.fx"));
                }
                if let Some(name) = &step.out {
                    let product = rel.join(name);
                    match step.verb.as_str() {
                        "inspect" | "compare" => {
                            out["review"] = json!(product.join("report.json"));
                            out.as_object_mut().unwrap().remove("flags");
                            if step.verb == "inspect" {
                                let review = sub.join(name);
                                // A generated chart should not redirect delivery
                                // to its listening copy instead of the master.
                                if (!step.proof || out.get("mix").is_none())
                                    && review.join("mix.wav").is_file()
                                {
                                    out["mix"] = json!(product.join("mix.wav"));
                                    if let Ok(data) =
                                        disk::read_json::<Value>(&review.join("report.json"))
                                    {
                                        levels(&mut out, &data["audio"]["mix"]);
                                    }
                                }
                                if let Ok(data) = disk::read_json::<Value>(&sub.join("result.json"))
                                    && let Some(flags) = data.get("flags")
                                {
                                    out["flags"] = flags.clone();
                                }
                            }
                        }
                        "sequence" | "atlas" | "layers" => {
                            out["manifest"] = json!(product.join("manifest.json"));
                            if step.flags.iter().any(|f| f == "--wav") {
                                out["mix"] = json!(product.join("mix.wav"));
                            }
                        }
                        "audio" => out["mix"] = json!(product),
                        _ => {}
                    }
                    if (step.verb == "audio" || step.uses_png_spool())
                        && let Ok(data) = disk::read_json::<Value>(&sub.join("result.json"))
                        && data["peak_db"].is_number()
                        && (step.verb != "render" || out.get("mix").is_none())
                    {
                        levels(&mut out, &data);
                    }
                    artifacts.push(rel.join(name));
                    let preview = match step.verb.as_str() {
                        "sheet" | "frame" => Some(sub.join(name)),
                        "compare" => Some(sub.join(name).join("compare.png")),
                        "inspect" => {
                            let sheet = sub.join(name).join("sheet.png");
                            let sound = sub.join(name).join("sound.png");
                            Some(if (step.proof && sound.is_file()) || !sheet.is_file() {
                                sound
                            } else {
                                sheet
                            })
                        }
                        _ => None,
                    };
                    if let Some(path) = preview {
                        out["preview"] = json!(path);
                    }
                } else {
                    artifacts.push(rel.join(if step.verb == "set" {
                        "scene.fx"
                    } else {
                        "result.json"
                    }));
                }
                if let Some(stems) = &step.stems {
                    artifacts.push(rel.join(stems));
                }
            }
            out["pass"] = json!(pass.name);
            out["dir"] = json!(dir);
            out["artifacts"] = json!(artifacts);
            if s.phase == Phase::Waiting {
                out["approve"] = json!(format!("{} {}", self.command("approve"), pass.name));
            }
        }
        if let Some(pass) = self.passes.get(s.pass) {
            out["next"] = json!(pass.name);
            if s.phase == Phase::Work {
                if let Some(step) = pass.steps.get(s.step) {
                    out["command"] = json!(step.verb);
                    out["line"] = json!(step.line);
                    if s.total != 0 {
                        out["frames"] = json!(self.frame_progress(step));
                        out["total"] = json!(s.total);
                        out["spool"] = json!(self.spool());
                    }
                }
                out["completed_steps"] = json!(s.step);
            }
        }
        if state == "failed"
            && let Some(error) = &s.error
        {
            out["error"] = json!(error);
        }
        if matches!(state, "paused" | "failed") {
            out["resume"] = json!(self.command("resume"));
        }
        Ok(out)
    }
}
