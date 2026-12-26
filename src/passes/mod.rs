//! Local, single-writer, crash-resumable batches. No terminal state or daemon.
mod disk;
mod frames;
mod plan;
mod report;
mod work;

use clap::Subcommand;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{self, File, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use strikeframe::{render::Engine, scene::Document};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const RUN_HELP: &str = "Example plan (steps use the current scene, output names optional)
  input shot.fx
  pass draft
  check
  frame -a hit
  pass finish
  set blade.width=.6
  sheet -a 0,hit,hit+3f,end
  render -o cut.avi

  fx run cuts.plan -o work --manual
  fx approve work draft -s hit.at=520ms
  fx run - -o auto --delay-ms 800

Input is relative to the plan or cwd for stdin. Use check, set, frame,
sheet, inspect, compare -s, audio, render, sequence or atlas. No shell.
One JSON line per pass. Open preview or reuse scene as a new input.
Render, sequence and atlas keep each finished frame. Use fx status,
stop or resume DIR. A manual gate always needs explicit approval.";

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Run a plan with crash recovery and optional review gates
    #[command(after_help = RUN_HELP)]
    Run {
        /// Plan file, or - for stdin
        #[arg(value_name = "FILE")]
        plan: PathBuf,
        /// Fresh job directory
        #[arg(short, long, value_name = "DIR")]
        out: PathBuf,
        /// Stop after every pass until fx approve DIR NAME
        #[arg(long, conflicts_with = "delay_ms")]
        manual: bool,
        /// Pause between automatic passes after flushing the preview
        #[arg(long, value_name = "MS")]
        delay_ms: Option<u64>,
    },
    /// Show the last preview, progress and next action
    #[command(after_help = "Example\n  fx status work")]
    Status { dir: PathBuf },
    /// Resume interrupted work or retry a failure. Never grants approval
    #[command(after_help = "Example\n  fx resume work")]
    Resume { dir: PathBuf },
    /// Accept a named pass and continue, optionally editing what follows
    #[command(
        after_help = "Examples\n  fx approve work draft\n  fx approve work draft -s blade.width=.55\n\nUse the name in fx status DIR. Only the current gate can be accepted."
    )]
    Approve {
        dir: PathBuf,
        name: String,
        /// Apply once to subsequent work. Repeat for multiple edits
        #[arg(short, long, value_name = "ID.KEY=VALUE")]
        set: Vec<String>,
    },
    /// Request a pause at the next command or render frame
    #[command(after_help = "Example\n  fx stop work\n  fx resume work")]
    Stop { dir: PathBuf },
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
enum Phase {
    Work,
    Waiting,
    Announce,
    Delay(u64),
    Done,
}

#[derive(Serialize, Deserialize)]
struct State {
    snapshot: u32,
    chain: u32,
    phase: Phase,
    pass: usize,
    step: usize,
    frames: u32,
    total: u32,
    // Indexed by the first pass affected. Reconstruct from the immutable
    // source, so even non-idempotent edits (e.g. key=~) are applied once.
    changes: BTreeMap<usize, Vec<String>>,
    error: Option<String>,
}

impl State {
    fn new(snapshot: u32) -> Self {
        Self {
            snapshot,
            chain: snapshot,
            phase: Phase::Work,
            pass: 0,
            step: 0,
            frames: 0,
            total: 0,
            changes: BTreeMap::new(),
            error: None,
        }
    }

    fn with_edits(&self, pass: usize, previous: u32) -> Result<u32> {
        match self.changes.get(&pass) {
            Some(edits) => Ok(crc32fast::hash(&serde_json::to_vec(&(
                pass, previous, edits,
            ))?)),
            None => Ok(previous),
        }
    }
}

struct Job {
    root: PathBuf,
    source: Document,
    passes: Vec<plan::Pass>,
    snapshot: disk::Snapshot,
    state: State,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn lock(file: &File) -> Result<bool> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn check_path(path: &Path) -> Result<()> {
    if path.to_str().is_none_or(|s| s.contains(char::is_control)) {
        return Err("job path must be UTF-8 with no control characters".into());
    }
    Ok(())
}

impl Command {
    pub(crate) fn run(self) -> strikeframe::scene::Result<Value> {
        self.dispatch().map_err(|e| e.to_string())
    }

    fn dispatch(self) -> Result<Value> {
        let dir = match &self {
            Self::Run {
                plan,
                out,
                manual,
                delay_ms,
            } => {
                check_path(out)?;
                let (job, _guard) = Job::create(plan, out, *manual, delay_ms.unwrap_or_default())?;
                return job.drive();
            }
            Self::Status { dir }
            | Self::Resume { dir }
            | Self::Approve { dir, .. }
            | Self::Stop { dir } => dir,
        };
        let root = dir
            .canonicalize()
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        check_path(&root)?;
        let guard = disk::file(&root.join("lock"))?;
        let busy = !lock(&guard)?;
        let mut job = Job::open(&root)?;
        match self {
            Self::Status { .. } => return job.report(busy),
            Self::Stop { .. } => {
                if busy && !matches!(job.state.phase, Phase::Done | Phase::Waiting) {
                    disk::publish(&root.join("stop"), b"pause")?;
                    return Ok(json!({"state":"stopping"}));
                }
                return job.report(false);
            }
            _ if busy => return Err("job already running. Use fx status DIR or fx stop DIR".into()),
            _ => {}
        }
        // A fresh resume supersedes any *old* pause request. Clear it before
        // verification, which can take time on a large previously accepted movie.
        if job.stop_requested()? {
            fs::remove_file(root.join("stop"))?;
        }
        job.verify_history()?;
        if let Self::Approve { name, set, .. } = self {
            job.approve(&name, set)?;
        }
        if matches!(job.state.phase, Phase::Done | Phase::Waiting) {
            return job.report(false);
        }
        job.drive()
    }
}

impl Job {
    fn pass_dir(&self, index: usize) -> PathBuf {
        self.root.join(self.passes[index].dir(index))
    }

    fn spool(&self) -> PathBuf {
        self.pass_dir(self.state.pass)
            .join(format!("frames-{:03}", self.state.step + 1))
    }

    fn stop_requested(&self) -> Result<bool> {
        Ok(self.root.join("stop").try_exists()?)
    }

    fn command(&self, action: &str) -> String {
        let path = self.root.to_string_lossy().replace('\'', "'\\''");
        format!("fx {action} '{path}'")
    }

    fn current(&self) -> Result<Document> {
        let mut doc = self.source.clone();
        for (i, pass) in self.passes.iter().enumerate().take(self.state.pass + 1) {
            if let Some(edits) = self.state.changes.get(&i) {
                doc = doc.patch(edits)?;
            }
            let count = if i == self.state.pass {
                self.state.step
            } else {
                pass.steps.len()
            };
            for step in pass.steps.iter().take(count).filter(|s| s.verb == "set") {
                doc = step.variant(&doc)?;
            }
        }
        Ok(doc)
    }

    fn approve(&mut self, name: &str, edits: Vec<String>) -> Result<()> {
        let i = self.state.pass;
        if self.state.phase != Phase::Waiting || self.passes[i - 1].name != name {
            return Err(format!(
                "no pending approval for '{name}'. Run {}",
                self.command("status")
            )
            .into());
        }
        if !edits.is_empty() {
            if i == self.passes.len() {
                return Err("no following pass to edit".into());
            }
            let next = self.current()?.patch(&edits)?;
            plan::validate(next, &self.passes[i..], |doc| {
                self.snapshot.rebase(doc).map(|_| ())
            })?;
            self.state.changes.insert(i, edits);
            self.state.chain = self.state.with_edits(i, self.state.chain)?;
        }
        // Consent and edits become durable together before touching the next pass.
        self.state.phase = if i == self.passes.len() {
            Phase::Done
        } else {
            Phase::Work
        };
        self.save()
    }

    fn drive(mut self) -> Result<Value> {
        let mut engine = Engine::new();
        let mut doc = self.current()?;
        loop {
            match self.state.phase {
                Phase::Waiting | Phase::Done => return self.report(false),
                Phase::Announce => {
                    let mut out = io::stdout().lock();
                    writeln!(out, "{}", self.report(true)?)?;
                    out.flush()?;
                    drop(out);
                    // Count from a successful flush. If the consumer disappears
                    // before that, the same completed result will be replayed.
                    self.state.phase = if self.snapshot.delay_ms == 0 {
                        Phase::Work
                    } else {
                        Phase::Delay(now_ms().saturating_add(self.snapshot.delay_ms))
                    };
                    self.save()?;
                    continue;
                }
                Phase::Delay(until) => {
                    while let Some(left) = until.checked_sub(now_ms()) {
                        if left == 0 {
                            break;
                        }
                        if self.stop_requested()? {
                            return self.report(false);
                        }
                        std::thread::sleep(Duration::from_millis(left.min(50)));
                    }
                    self.state.phase = Phase::Work;
                    self.save()?;
                }
                Phase::Work => {}
            }

            let pi = self.state.pass;
            if self.state.step == self.passes[pi].steps.len() {
                self.state.pass += 1;
                self.state.step = 0;
                self.state.phase = if self.snapshot.manual {
                    Phase::Waiting
                } else if self.state.pass == self.passes.len() {
                    Phase::Done
                } else {
                    Phase::Announce
                };
                self.save()?;
                continue;
            }
            if self.stop_requested()? {
                return self.report(false);
            }
            if self.state.error.take().is_some() {
                self.save()?;
            }
            let step = self.passes[pi].steps[self.state.step].clone();
            match self.perform(&mut engine, &doc, &step) {
                Ok(false) => return self.report(false),
                Ok(true) if step.verb == "set" => doc = step.variant(&doc)?,
                Ok(true) => {}
                Err(e) => {
                    let error = format!(
                        "pass {}, line {} ({}): {e}",
                        self.passes[pi].name, step.line, step.verb
                    );
                    self.state.error = Some(error.clone());
                    self.save()?;
                    return Err(format!("{error}. Retry with {}", self.command("resume")).into());
                }
            }
        }
    }
}
