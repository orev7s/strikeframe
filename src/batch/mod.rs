//! Fan out to ordinary manual jobs, then meet at a durable review gate.
//! The only operation that can authorize the next pass is commit_decision.
//! A retry follows saved decisions, never infers consent from child state.
mod audition;
mod board;
mod manifest;
mod report;
mod store;
mod workers;

use clap::Subcommand;
use manifest::Manifest;
use rayon::{ThreadPool, ThreadPoolBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use strikeframe::render::StageCache;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) const HELP: &str = "Twelve shots, one board, no server (run each line separately)
  fx batch example | fx batch run - -o studio --jobs 12 --manual
  fx batch status studio
  fx batch approve studio proof --only strike,frost -s strike:blade.width=.62
  fx batch approve studio finish

Hear twelve sound designs in board order
  fx batch example --audio | fx batch run - -o foley --manual
  fx batch audition foley -o listen
  fx batch approve foley proof --only shield,lock -s shield:arc.pitch=-4 -s lock:pin.pan=.28
  fx batch approve foley finish

Open preview to compare shots. Find each scene, mix and artifact in report.
For just one shot use fx status studio/shots/ink. Resolve scene and dir
from the report folder, then mix, review, manifest and artifacts from dir.
Without --manual, one JSON line per pass. Interrupt with fx batch stop DIR,
then fx batch resume DIR. A manual gate always needs explicit approval.
See fx batch run --help for authoring and fx batch approve --help for edits.";

const AUTHOR: &str = "UTF-8 manifest, one command per line. Try fx batch example > shots.batch
  shot blue @strike red.value=#236dff
  shot hot @inferno at=hit+26f
  shot custom \"my shot.fx\"
  shot inline
    scene Burst dur=1s
    mark hit 300ms
    flash spark at=hit
    sfx thump impact at=hit
  pass proof
    frame -a {at} --size 384x256
  pass finish
    inspect --size 450x300
    render -o cut.avi

Use 1..64 shots. Paths resolve from the manifest or cwd for stdin. Assets
stay relative to their scene. {at} uses the shot's at= time, else hit or
its first effect peak. Without passes each shot gets a small frame or
sound chart. Shared passes use fx run commands, without input arguments.
Use fx batch check FILE first to validate snapshots without rendering.";

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Print a self-contained, editable twelve-shot manifest to stdout
    #[command(after_help=HELP)]
    Example {
        /// Twelve procedural sound effects, then a pass with individual stems
        #[arg(long)]
        audio: bool,
    },
    /// Join the current board's masters losslessly, with a sample index
    #[command(
        after_help = "fx batch example --audio | fx batch run - -o foley --manual
fx batch audition foley -o listen

Requires an idle waiting or done batch with a mix per shot. Writes
audition.wav and index.json. Leaves approvals and original files untouched."
    )]
    Audition {
        /// Existing batch directory
        #[arg(value_name = "BATCH_DIR")]
        dir: PathBuf,
        /// Fresh directory outside the batch
        #[arg(short, long, value_name = "FRESH_DIR")]
        out: PathBuf,
    },
    /// Validate every shot, asset path and pass without rendering or keeping files
    #[command(after_help=AUTHOR)]
    Check {
        /// Manifest path, or - for stdin
        file: PathBuf,
    },
    /// Render independent shots together and publish one review board per pass
    #[command(after_help=AUTHOR)]
    Run {
        /// Manifest path, or - for stdin
        file: PathBuf,
        /// Fresh batch directory
        #[arg(short, long, value_name = "DIR")]
        out: PathBuf,
        /// Worker cap 1..32 (default up to 4). Large frames can lower active shots
        #[arg(short,long,value_parser=clap::value_parser!(u8).range(1..=32))]
        jobs: Option<u8>,
        /// Exit after each pass until fx batch approve DIR PASS
        #[arg(long, conflicts_with = "delay_ms")]
        manual: bool,
        /// Wait after flushing each intermediate automatic pass
        #[arg(long, value_name = "MS")]
        delay_ms: Option<u64>,
    },
    /// Show current progress, board, detailed report and next action
    #[command(after_help=HELP)]
    Status { dir: PathBuf },
    /// Pause scheduling and request a stop between commands or export frames
    #[command(
        after_help = "fx batch stop studio\nfx batch status studio\nWait for paused before running fx batch resume studio."
    )]
    Stop { dir: PathBuf },
    /// Retry failed or interrupted work. Never grants manual approval
    #[command(after_help=HELP)]
    Resume {
        dir: PathBuf,
        /// Override the saved worker cap for this invocation
        #[arg(short,long,value_parser=clap::value_parser!(u8).range(1..=32))]
        jobs: Option<u8>,
    },
    /// Accept a waiting pass, optionally narrowing or editing subsequent work
    #[command(
        after_help = "fx batch approve studio proof --only frost,ink -s frost:ice.value=#70aeff
fx batch approve studio finish

Use the current pass name from fx batch status DIR. All edits are validated
before anyone advances. Repeat -s for each change. The final gate has no
following pass to edit. Omitted shots stay at their own gate under DIR/shots.
After an interruption use fx batch resume DIR to finish the saved decision."
    )]
    Approve {
        dir: PathBuf,
        pass: String,
        /// Keep just these active shots for the remainder of this batch
        #[arg(long, value_delimiter = ',', value_name = "NAME,NAME")]
        only: Vec<String>,
        /// Edit a selected shot from the next pass onward. Repeatable
        #[arg(short, long, value_name = "NAME:ID.KEY=VALUE")]
        set: Vec<String>,
        /// Override the saved worker cap for this invocation
        #[arg(short,long,value_parser=clap::value_parser!(u8).range(1..=32))]
        jobs: Option<u8>,
    },
}

#[derive(Serialize, Deserialize)]
struct Shot {
    name: String,
    snapshot: u32,
    costs: Vec<u64>,
}

#[derive(Serialize, Deserialize)]
struct Decision {
    pass: String,
    selected: Vec<String>,
    edits: BTreeMap<String, Vec<String>>,
}

#[derive(Serialize, Deserialize, PartialEq, Clone, Copy)]
enum Phase {
    Work,
    Waiting,
    Announce,
    Delay(u64),
    Done,
}

#[derive(Serialize, Deserialize)]
struct Batch {
    shots: Vec<Shot>,
    passes: Vec<String>,
    jobs: usize,
    manual: bool,
    delay_ms: u64,
    decisions: Vec<Decision>,
    phase: Phase,
    last: Option<report::Summary>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn emit(value: Value) -> Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{value}")?;
    out.flush()?;
    Ok(())
}

fn pool(jobs: usize, count: usize) -> Result<ThreadPool> {
    Ok(ThreadPoolBuilder::new()
        .num_threads(jobs.min(count))
        .build()?)
}

impl Command {
    pub(crate) fn run(self) -> strikeframe::scene::Result<()> {
        self.execute().map_err(|e| e.to_string())
    }

    fn execute(self) -> Result<()> {
        let default_jobs = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let (mut batch, root, guard, pool) = match &self {
            Self::Audition { dir, out } => return emit(audition::run(dir, out)?),
            Self::Example { audio } => {
                let mut out = io::stdout().lock();
                out.write_all(if *audio {
                    include_bytes!("../../examples/foley.batch")
                } else {
                    include_bytes!("../../examples/studio.batch")
                })?;
                return Ok(out.flush()?);
            }
            Self::Check { file } => {
                let m = Manifest::load(file)?;
                let temp = tempfile::tempdir()?;
                let pool = pool(default_jobs, m.len())?;
                m.prepare(&pool, temp.path())?;
                return emit(json!({"state":"valid","shots":m.len(),"passes":m.names}));
            }
            Self::Status { dir } | Self::Stop { dir } => {
                return emit(store::observe(dir, matches!(self, Self::Stop { .. }))?);
            }
            Self::Run {
                file,
                out,
                jobs,
                manual,
                delay_ms,
            } => {
                let manifest = Manifest::load(file)?;
                let (temp, root) = store::stage(out)?;
                let jobs = jobs.map_or(default_jobs, usize::from);
                let pool = pool(jobs, manifest.len())?;
                fs::create_dir(temp.path().join("shots"))?;
                let shots = manifest.prepare(&pool, temp.path())?;
                let batch = Batch {
                    shots,
                    passes: manifest.names,
                    jobs,
                    manual: *manual,
                    delay_ms: delay_ms.unwrap_or_default(),
                    decisions: vec![],
                    phase: Phase::Work,
                    last: None,
                };
                let guard = store::commit(temp, &root, &batch)?;
                (batch, root, guard, pool)
            }
            Self::Resume { dir, jobs } | Self::Approve { dir, jobs, .. } => {
                let (root, guard, batch) = store::open(dir)?;
                let pool = pool(jobs.map_or(batch.jobs, usize::from), batch.active().len())?;
                (batch, root, guard, pool)
            }
        };
        let outcome = (|| {
            if let Self::Approve {
                pass, only, set, ..
            } = self
            {
                if batch.phase != Phase::Waiting || pass != batch.current() {
                    return Err(format!(
                        "no pending approval for '{pass}'. Use fx batch status DIR"
                    )
                    .into());
                }
                batch.commit_decision(&root, &pool, only, set)?;
            } else if matches!(batch.phase, Phase::Waiting | Phase::Done) {
                batch.verify_checkpoint(&root, &pool)?;
                return emit(batch.summary(&root, false, false, false));
            }
            batch.drive(&root, &pool)
        })();
        store::finish(&root, guard)?;
        outcome
    }
}

impl Batch {
    fn current(&self) -> &str {
        &self.passes[self.decisions.len().min(self.passes.len() - 1)]
    }

    fn active(&self) -> Vec<&Shot> {
        self.shots
            .iter()
            .filter(|s| {
                self.decisions
                    .last()
                    .is_none_or(|d| d.selected.contains(&s.name))
            })
            .collect()
    }

    fn commit_decision(
        &mut self,
        root: &Path,
        pool: &ThreadPool,
        only: Vec<String>,
        set: Vec<String>,
    ) -> Result<()> {
        let mut names = HashSet::new();
        let mut selected: Vec<_> = self.active().iter().map(|s| s.name.clone()).collect();
        for name in &only {
            if !selected.contains(name) || !names.insert(name) {
                return Err(
                    format!("unknown, inactive or duplicate shot '{name}' in --only").into(),
                );
            }
        }
        if !names.is_empty() {
            selected.retain(|n| names.contains(n));
        }
        let mut edits = BTreeMap::<String, Vec<String>>::new();
        for edit in set {
            let (id, change) = edit.split_once(':').ok_or("use -s NAME:ID.KEY=VALUE")?;
            if !selected.iter().any(|n| n == id) {
                return Err(format!("shot '{id}' is not selected").into());
            }
            edits.entry(id.into()).or_default().push(change.into());
        }
        let decision = Decision {
            pass: self.current().into(),
            selected,
            edits,
        };
        self.last
            .as_ref()
            .ok_or("missing batch review")?
            .verify(root)?;
        self.preflight(root, pool, &decision)?;
        self.decisions.push(decision);
        self.phase = Phase::Work;
        store::save(root, self)
    }

    fn drive(&mut self, root: &Path, pool: &ThreadPool) -> Result<()> {
        let stages = StageCache::default();
        loop {
            match self.phase {
                Phase::Waiting | Phase::Done => {
                    return emit(self.summary(root, false, false, false));
                }
                Phase::Announce => {
                    // Broken pipe? Leave Announce durable and replay on resume.
                    emit(self.summary(root, true, false, false))?;
                    self.phase = Phase::Delay(now_ms().saturating_add(self.delay_ms));
                    store::save(root, self)?;
                }
                Phase::Delay(until) => {
                    while now_ms() < until && !root.join("stop").try_exists()? {
                        std::thread::sleep(Duration::from_millis(
                            until.saturating_sub(now_ms()).min(50),
                        ));
                    }
                    if root.join("stop").try_exists()? {
                        return emit(self.summary(root, false, false, false));
                    }
                    self.commit_decision(root, pool, vec![], vec![])?;
                }
                Phase::Work => {
                    let finishing = self.decisions.len() == self.passes.len();
                    let result = self.perform(root, pool, &stages)?;
                    let errors = result.errors();
                    let complete = result.completed == result.selected;
                    self.last = Some(result);
                    if complete {
                        self.phase = if finishing {
                            Phase::Done
                        } else if self.manual {
                            Phase::Waiting
                        } else if self.decisions.len() + 1 == self.passes.len() {
                            Phase::Delay(0)
                        } else {
                            Phase::Announce
                        };
                    }
                    store::save(root, self)?;
                    if !complete {
                        emit(self.summary(root, false, false, false))?;
                        if let Some(error) = errors {
                            return Err(error.into());
                        }
                        return Ok(());
                    }
                }
            }
        }
    }
}
