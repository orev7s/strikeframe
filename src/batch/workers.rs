//! A fixed number of queue consumers bounds simultaneous shots even if a
//! nested Rayon operation runs another task while waiting for its own tiles.
use super::{Batch, Decision, Result, Shot, manifest, report, store};
use crate::passes::{self, Command as Pass};
use rayon::{ThreadPool, prelude::*};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, Instant},
};
use strikeframe::{
    render::{Engine, StageCache},
    scene,
};

impl Shot {
    pub(super) fn dir(&self, root: &Path) -> PathBuf {
        root.join("shots").join(&self.name)
    }
    fn verify(&self, dir: &Path, applied: &[Decision]) -> scene::Result<()> {
        store::directory(dir)?;
        let (snapshot, changes) = passes::batch_cursor(dir)?;
        if self.snapshot != snapshot {
            return Err("shot snapshot differs from the prepared batch".into());
        }
        let expected = applied
            .iter()
            .enumerate()
            .filter_map(|(i, d)| d.edits.get(&self.name).map(|v| (i + 1, v)));
        if !expected.eq(changes.iter().map(|(&i, v)| (i, v))) {
            return Err("shot edits differ from the saved batch approvals".into());
        }
        Ok(())
    }
}

impl Batch {
    pub(super) fn verify_checkpoint(&self, root: &Path, pool: &ThreadPool) -> Result<()> {
        self.last
            .as_ref()
            .ok_or("missing batch review")?
            .verify(root)?;
        let stages = StageCache::default();
        pool.install(|| {
            self.active().par_iter().try_for_each(|shot| {
                let check = || -> scene::Result<()> {
                    let dir = shot.dir(root);
                    shot.verify(&dir, &self.decisions)?;
                    if self.phase == super::Phase::Waiting {
                        passes::preflight_approval(&dir, self.current(), &[])
                    } else {
                        if store::status(&dir)?["state"] != "done" {
                            return Err("completed shot has changed".into());
                        }
                        Pass::Resume { dir }
                            .run_quiet(&mut Engine::with_stage_cache(stages.clone()))?;
                        Ok(())
                    }
                };
                check().map_err(|e| format!("shot '{}': {e}", shot.name))
            })
        })?;
        Ok(())
    }

    pub(super) fn preflight(
        &mut self,
        root: &Path,
        pool: &ThreadPool,
        decision: &Decision,
    ) -> Result<()> {
        let results = pool.install(|| {
            self.shots
                .par_iter()
                .enumerate()
                .filter(|(_, s)| decision.selected.contains(&s.name))
                .map(|(i, s)| {
                    let check = || -> scene::Result<_> {
                        let dir = s.dir(root);
                        s.verify(&dir, &self.decisions)?;
                        let edits = decision.edits.get(&s.name).map_or(&[][..], Vec::as_slice);
                        passes::preflight_approval(&dir, &decision.pass, edits)?;
                        if edits.is_empty() {
                            return Ok(None);
                        }
                        let next = self
                            .passes
                            .get(self.decisions.len() + 1)
                            .ok_or("no following pass to edit")?;
                        let costs = manifest::revised_costs(&dir, next, edits)?;
                        Ok(Some((i, costs)))
                    };
                    check().map_err(|e| format!("shot '{}': {e}", s.name))
                })
                .collect::<Vec<_>>()
        });
        for result in results {
            if let Some((i, costs)) = result? {
                self.shots[i].costs = costs;
            }
        }
        Ok(())
    }

    fn advance(&self, root: &Path, s: &Shot, engine: &mut Engine) -> scene::Result<Value> {
        let dir = s.dir(root);
        let before = store::status(&dir)?;
        let previous = self
            .decisions
            .last()
            .filter(|d| before["state"] == "waiting" && before["pass"] == d.pass);
        let count = self.decisions.len() - usize::from(previous.is_some());
        s.verify(&dir, &self.decisions[..count])?;
        let target = self.passes.get(self.decisions.len());
        let cmd = if let Some(d) = previous {
            Pass::Approve {
                dir: dir.clone(),
                name: d.pass.clone(),
                set: d.edits.get(&s.name).cloned().unwrap_or_default(),
            }
        } else {
            // A crash can leave any mix of already advanced, paused, failed
            // and untouched jobs. Resume verifies receipts even at a gate.
            let expected = match before["state"].as_str() {
                Some("done") => target.is_none(),
                Some("waiting") => target.is_some_and(|p| before["pass"] == *p),
                Some("paused" | "failed") => target.is_some_and(|p| before["next"] == *p),
                _ => false,
            };
            if !expected {
                return Err("shot was advanced independently or is busy. Check its status".into());
            }
            Pass::Resume { dir: dir.clone() }
        };
        let result = cmd.run_quiet(engine).map_err(|error| {
            // A child runner cannot resume a group decision. The outer
            // summary supplies the right resume command for the whole batch.
            match error.rsplit_once(". Retry with fx resume ") {
                Some((message, _)) => message.to_owned(),
                None => error,
            }
        })?;
        s.verify(&dir, &self.decisions)?;
        match result["state"].as_str() {
            Some("done") if target.is_none() => Ok(result),
            Some("waiting") if target.is_some_and(|p| result["pass"] == *p) => Ok(result),
            Some("paused") if target.is_some_and(|p| result["next"] == *p) => Ok(result),
            _ => Err("shot did not reach the expected gate".into()),
        }
    }

    // Estimate the worst combination that could run at once. Leave headroom
    // for shared stages, the supervisor and codecs. This is not a memory quota.
    pub(super) fn capacity(&self, workers: usize) -> usize {
        let mut costs: Vec<_> = self
            .active()
            .iter()
            .map(|s| {
                s.costs
                    .get(self.decisions.len())
                    .copied()
                    .unwrap_or_default()
            })
            .collect();
        costs.sort_unstable_by(|a, b| b.cmp(a));
        let mut bytes = 0;
        costs
            .iter()
            .take(workers)
            .take_while(|&&c| {
                bytes += c;
                bytes <= 1 << 30
            })
            .count()
            .max(1)
    }

    pub(super) fn perform(
        &self,
        root: &Path,
        pool: &ThreadPool,
        stages: &StageCache,
    ) -> Result<report::Summary> {
        let start = Instant::now();
        let shots = self.active();
        let jobs = self.capacity(pool.current_num_threads());
        let next = AtomicUsize::new(0);
        let active = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let stop = root.join("stop");
        let (send, receive) = mpsc::channel();
        let mut items: Vec<_> = shots.iter().map(|_| json!({"state":"queued"})).collect();
        pool.in_place_scope(|scope| {
            for _ in 0..jobs {
                let (send, next, active, peak, shots, stop) =
                    (send.clone(), &next, &active, &peak, &shots, &stop);
                scope.spawn(move |_| {
                    let mut engine = Engine::with_stage_cache(stages.clone());
                    while !stop.exists() {
                        let i = next.fetch_add(1, Relaxed);
                        let Some(s) = shots.get(i) else { break };
                        let began = start.elapsed();
                        peak.fetch_max(active.fetch_add(1, Relaxed) + 1, Relaxed);
                        let result = self.advance(root, s, &mut engine);
                        active.fetch_sub(1, Relaxed);
                        let mut item =
                            result.unwrap_or_else(|error| json!({"state":"failed","error":error}));
                        item["start_us"] = json!(began.as_micros());
                        item["elapsed_us"] = json!((start.elapsed() - began).as_micros());
                        if send.send((i, item)).is_err() {
                            break;
                        }
                        // Keep immutable stages hot, discard this shot's private
                        // media and fluid state before accepting another shot.
                        engine.clear();
                    }
                });
            }
            drop(send);
            // The calling thread supervises stops. Repeat until workers drain:
            // a child may still be acquiring its lock on the first stop probe.
            loop {
                match receive.recv_timeout(Duration::from_millis(40)) {
                    Ok((i, item)) => items[i] = item,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if stop.exists() {
                            for (s, v) in shots.iter().zip(&items) {
                                if v["state"] == "queued" && store::directory(&s.dir(root)).is_ok()
                                {
                                    let _ = Pass::Stop { dir: s.dir(root) }.run();
                                }
                            }
                        }
                    }
                }
            }
        });
        self.record(
            root,
            items,
            jobs,
            peak.load(Relaxed),
            start,
            jobs < pool.current_num_threads().min(shots.len()),
        )
    }
}
