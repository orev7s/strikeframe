//! Local, single-writer, crash-resumable batches. No terminal state or daemon.
mod batch;
mod disk;
mod frames;
mod plan;
mod report;
mod work;

pub(crate) use batch::{batch_cursor, batch_file_crc, preflight_approval, prepare};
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

const RUN_HELP: &str = "Example in a fresh directory (POSIX shell)
fx new strike -o shot.fx
cat > cuts.plan <<'PLAN'
input shot.fx
pass draft
  check
  frame -a hit --size 450x300
pass finish
  set blade.width=.6
  sheet -a 0,hit,hit+3f,end --size 360x240
  render --size 450x300 -o cut.avi
PLAN

Manual review (run one command at a time)
fx run cuts.plan -o work --manual
fx approve work draft -s hit.at=520ms
fx approve work finish
fx status work

Automatic review from stdin
fx run - -o auto --delay-ms 800 < cuts.plan

Input is relative to the plan or cwd for stdin. Use check, set, frame,
sheet, inspect, compare -s, audio, render, sequence, atlas or layers. No shell.
One JSON line per pass. Open preview or reuse scene as a new input.
Render, sequence, atlas and layers keep each finished frame. Try
layers --frames 28..33 --size 450x300 for HDR. Use fx status, stop
or resume DIR. A manual gate always needs explicit approval.";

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
    #[command(
        after_help = "Example\n  fx status work\n\nOpen preview or reuse scene. Resolve artifacts, mix, manifest and review\nagainst dir. At a gate use the reported approve command. After interruption\nuse fx resume DIR. During export, frames can reach total before assembly ends."
    )]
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
    /// Pause an active job between commands or export frames
    #[command(
        after_help = "Example\n  fx stop work\n  fx status work\n\nA stopping reply means a pause was requested. Wait for paused before\nusing fx resume work. A finished pass may reach waiting or done first."
    )]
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

fn lock(file: &File, observe: bool) -> Result<bool> {
    let result = if observe {
        file.try_lock_shared()
    } else {
        file.try_lock()
    };
    match result {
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

// Keep the probe and writer handoff together. The long-lived lock still
// belongs only to a runner. Never hold control across plan parsing, history
// verification, rendering or a write to the caller's pipe.
fn control(root: &Path) -> Result<File> {
    let path = root.join("control");
    if !path.try_exists()? {
        // Jobs from before the handoff lock was introduced.
        Job::read_state(root)?;
        match File::create_new(&path) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    let gate = disk::file(&path)?;
    gate.lock()?;
    Ok(gate)
}

fn clear_stop(root: &Path) -> Result<()> {
    match fs::remove_file(root.join("stop")) {
        Ok(()) => disk::sync(root),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn with_runner(root: &Path, guard: File, run: impl FnOnce() -> Result<Value>) -> Result<Value> {
    let outcome = run();
    // A late stop cannot spill into another invocation. On abrupt exit
    // the OS releases both locks, and resume discards the old request.
    let _gate = control(root)?;
    clear_stop(root)?;
    drop(guard);
    outcome
}

#[derive(Clone, Copy, PartialEq)]
enum Activity {
    Idle,
    Running,
    Stopping,
}

impl Command {
    pub(crate) fn run(self) -> strikeframe::scene::Result<Value> {
        self.dispatch(&mut Engine::new(), true)
            .map_err(|e| e.to_string())
    }

    /// In-process execution for a scheduler that owns the output stream.
    pub(crate) fn run_quiet(self, engine: &mut Engine) -> strikeframe::scene::Result<Value> {
        self.dispatch(engine, false).map_err(|e| e.to_string())
    }

    fn dispatch(self, engine: &mut Engine, announce: bool) -> Result<Value> {
        let dir = match &self {
            Self::Run {
                plan,
                out,
                manual,
                delay_ms,
            } => {
                check_path(out)?;
                let (job, guard) = Job::create(plan, out, *manual, delay_ms.unwrap_or_default())?;
                return with_runner(&job.root.clone(), guard, || job.drive(engine, announce));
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
        let gate = control(&root)?;
        let busy = !lock(
            &guard,
            matches!(self, Self::Status { .. } | Self::Stop { .. }),
        )?;
        let state = Job::read_state(&root)?;
        let runnable = !matches!(state.phase, Phase::Waiting | Phase::Done);
        match &self {
            Self::Status { .. } | Self::Stop { .. } => {
                let activity = if !busy || !runnable {
                    Activity::Idle
                } else if matches!(self, Self::Stop { .. }) {
                    disk::publish(&root.join("stop"), b"pause")?;
                    return Ok(json!({"state":"stopping"}));
                } else if root.join("stop").try_exists()? {
                    Activity::Stopping
                } else {
                    Activity::Running
                };
                drop(guard);
                drop(gate);
                return Job::open(&root, state)?.report(activity);
            }
            _ if busy => return Err("job already running. Use fx status DIR or fx stop DIR".into()),
            Self::Resume { .. } if !runnable => {
                drop(guard);
                drop(gate);
                let job = Job::open(&root, state)?;
                job.verify_history()?;
                return job.report(Activity::Idle);
            }
            Self::Approve { name, .. } if state.phase != Phase::Waiting => {
                drop(guard);
                drop(gate);
                return Err(Job::open(&root, state)?.no_approval(name));
            }
            _ => {}
        }

        if let Self::Approve { name, set, .. } = self {
            // While verification runs, observers still see the existing gate.
            drop(gate);
            let mut job = Job::open(&root, state)?;
            job.verify_history()?;
            job.validate_approval(&name, &set)?;
            clear_stop(&root)?;
            return with_runner(&root, guard, || {
                job.approve(set)?;
                job.drive(engine, announce)
            });
        }
        // Discard old requests before exposing the new writer to stop.
        clear_stop(&root)?;
        drop(gate);
        with_runner(&root, guard, || {
            let job = Job::open(&root, state)?;
            job.verify_history()?;
            job.drive(engine, announce)
        })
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

    fn no_approval(&self, name: &str) -> Box<dyn std::error::Error> {
        format!(
            "no pending approval for '{name}'. Run {}",
            self.command("status")
        )
        .into()
    }

    fn validate_approval(&self, name: &str, edits: &[String]) -> Result<()> {
        let i = self.state.pass;
        if self.state.phase != Phase::Waiting || self.passes[i - 1].name != name {
            return Err(self.no_approval(name));
        }
        if !edits.is_empty() {
            if i == self.passes.len() {
                return Err("no following pass to edit".into());
            }
            let next = self.current()?.patch(edits)?;
            plan::validate(next, &self.passes[i..], |doc| {
                self.snapshot.rebase(doc).map(|_| ())
            })?;
        }
        Ok(())
    }

    fn approve(&mut self, edits: Vec<String>) -> Result<()> {
        let i = self.state.pass;
        if !edits.is_empty() {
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

    fn drive(mut self, engine: &mut Engine, announce: bool) -> Result<Value> {
        let mut doc = self.current()?;
        loop {
            match self.state.phase {
                Phase::Waiting | Phase::Done => return self.report(Activity::Idle),
                Phase::Announce => {
                    if announce {
                        let mut out = io::stdout().lock();
                        let activity = if self.stop_requested()? {
                            Activity::Stopping
                        } else {
                            Activity::Running
                        };
                        writeln!(out, "{}", self.report(activity)?)?;
                        out.flush()?;
                    }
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
                            return self.report(Activity::Idle);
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
                return self.report(Activity::Idle);
            }
            if self.state.error.take().is_some() {
                self.save()?;
            }
            let step = self.passes[pi].steps[self.state.step].clone();
            match self.perform(engine, &doc, &step) {
                Ok(false) => return self.report(Activity::Idle),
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
