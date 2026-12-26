use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

const GUIDE: &str = r#"{about}

First shot
  fx new strike -o shot.fx
  fx frame shot.fx -a hit -o hit.png
  fx inspect shot.fx --size 360x240 -o review
Open review/sheet.png and play review/mix.wav. See review/report.json.

Try with -s, save with patch
  fx check shot.fx --ids --audio
  fx check shot.fx --show blade.width,knock.gain_db
  fx frame shot.fx -s hit.at=550ms -a hit+2f -o later.png
  fx patch shot.fx hit.at=550ms -o later.fx
  fx check later.fx --audio
  fx compare shot.fx -s knock.pitch=-5 --all-frames

Twelve shots, one board. Review each preview before approval.
  fx batch example | fx batch run - -o studio --jobs 12 --manual
  fx batch approve studio proof --only strike,frost
  fx batch audition studio -o listen
Play listen/audition.wav before accepting the two picks.
  fx batch approve studio finish
Resume with fx batch resume studio.

Restartable render (POSIX shell)
  fx run - -o cuts --manual <<'PLAN'
input shot.fx
pass cut
render -o clip.avi
PLAN
  fx status cuts
  fx approve cuts cut
--manual stops after each pass. Omit to run unattended.
Pause with fx stop cuts. Continue with fx resume cuts.

In-memory edits    fx session shot.fx
Keep history       fx session shot.fx --journal take
Reopen edits       fx session --resume take
One command per line, one JSON reply. Save with write -o take.fx.

fx help COMMAND    options and examples       fx --version
fx list            presets and kinds          fx spec   scene syntax
fx spec groups     focused settings           fx spec light.spot,sfx.eq
fx spec -k mesh    keys only                  fx spec slash.width,sfx.pitch
fx project         stage pixels               fx asset-info   GLB, OBJ
fx import          movie, PNG or WAV          fx assemble   one timeline
Export             sheet  audio  render  sequence  atlas  layers (EXR)

Use fresh paths. JSON except help, version, batch example and bare new.
Errors on stderr. In-session errors use stdout.
"#;

#[derive(Parser)]
#[command(name = "fx", version, about = "Strikeframe · headless visual effects and sound design",
    help_template = GUIDE)]
pub(super) struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Author, review and refine independent shots in parallel
    #[command(subcommand, after_help = crate::batch::HELP)]
    Batch(crate::batch::Command),
    #[command(flatten)]
    Pass(crate::passes::Command),
    /// Discover built-in presets, visual effects and sounds
    #[command(after_help = "Examples\n  fx list\n  fx new strike -o shot.fx\n  fx spec sparks")]
    List,
    Spec(Spec),
    /// Map stage points to pixels and frame fractions, or back to world positions
    #[command(after_help = super::project::HELP)]
    Project(super::project::Project),
    /// Validate a local GLB or OBJ and report bounds, parts and triangle counts
    #[command(
        after_help = "Example (POSIX shell)\n  printf '%s\\n' 'v -1 0 0' 'v 1 0 0' 'v 0 2 0' 'f 1 2 3' > shard.obj\n  fx asset-info shard.obj\n  fx spec mesh"
    )]
    AssetInfo {
        path: PathBuf,
    },
    /// Collect local scenes and presets on one editable, portable timeline
    #[command(after_help = super::assembly::HELP)]
    Assemble(super::assembly::Assemble),
    /// Turn a local movie, still PNG or WAV into an editable scene and its assets
    #[command(after_help = super::import::HELP)]
    Import(super::import::Import),
    /// Export scene-linear OpenEXR beauty, base and bloom for compositing
    #[command(after_help = super::layers::HELP)]
    Layers(super::layers::Layers),
    /// Write an editable preset, or print its source if -o is omitted
    #[command(
        after_help = "Examples\n  fx new strike -o shot.fx\n  fx new | fx check -\n  fx list"
    )]
    New {
        /// Use fx list to see all embedded sources
        #[arg(default_value = "strike")]
        preset: String,
        /// Scene file. Omit to pipe the source to another command
        #[arg(short, long, value_name = "FILE")]
        out: Option<PathBuf>,
        /// Replace an existing file
        #[arg(long, requires = "out")]
        force: bool,
    },
    /// Validate edits together and atomically write the result
    #[command(
        after_help = "Examples with the strike preset\n  fx patch shot.fx blade.width=.55 hit.at=540ms -o next.fx\n  fx patch next.fx blade.width=~ --in-place\n\nFind names with fx check shot.fx --ids. Use ID.kind=NAME to switch kinds.\nEdits are atomic. Keep relative asset paths valid from the saved file."
    )]
    Patch {
        #[command(flatten)]
        input: Input,
        /// Use id.key=~ to restore a default
        #[arg(value_name = "ID.KEY=VALUE")]
        edits: Vec<String>,
        #[command(flatten)]
        write: Write,
    },
    #[command(flatten)]
    Work(Work),
    /// Keep a scene and renderer warm. Feed one command per line on stdin
    #[command(
        after_help = "Examples with the strike preset (POSIX shell)\n  printf '%s\\n' 'show blade' 'frame -o test.png' | fx session shot.fx\n  printf '%s\\n' 'checkpoint v1' 'set blade.width=.5' | fx session shot.fx --journal take\n  printf '%s\\n' 'status' 'undo' 'redo' 'write -o copy.fx' | fx session --resume take\n\nOmit the input file in commands. Type help for details. One JSON line per\ncommand, including errors. By default EOF drops unsaved edits. A journal\nkeeps edits and history, leaves the input untouched and links assets in\nplace. Use write -o to save a copy. For restartable renders see fx help run."
    )]
    Session {
        /// Source scene. Stdin is reserved for commands
        #[arg(required_unless_present = "resume", conflicts_with = "resume")]
        file: Option<PathBuf>,
        /// Keep edits and history in a fresh local directory
        #[arg(long, value_name = "DIR", requires = "file", conflicts_with = "resume")]
        journal: Option<PathBuf>,
        /// Reopen an editing journal
        #[arg(long, value_name = "DIR")]
        resume: Option<PathBuf>,
    },
}

/// Get the .fx syntax, setting groups or individual controls
#[derive(Parser)]
#[command(
    name = "spec",
    after_help = "Examples
  fx spec
  fx spec groups
  fx spec -k light.area,mesh.motion,sfx.eq
  fx spec light.spot,light.shadows render.sampling
  fx spec slash.width,sfx.fire,light.cone,batch.run.jobs

Group topics with spaces or commas. A bad topic fails the group. Read
partial on stderr for valid answers. Retry only the missing terms.
With -k, common lists shared names once per family. Each topic adds its own.
Use fx list for kinds and fx check FILE --show ID.KEY,ID.KEY for shot values."
)]
pub(super) struct Spec {
    /// List names only. Omit topics for the group index
    #[arg(short, long)]
    pub keys: bool,
    /// Language topics, kinds, KIND.GROUP, KIND.KEY or COMMAND.FLAG
    pub topics: Vec<String>,
}

#[derive(Args)]
pub(super) struct Write {
    /// Save as a separate scene
    #[arg(short, long, value_name = "FILE", required_unless_present = "in_place")]
    pub out: Option<PathBuf>,
    /// Replace the input scene after successful validation
    #[arg(long, conflicts_with = "out")]
    pub in_place: bool,
    /// Replace an existing -o destination
    #[arg(long, requires = "out")]
    pub force: bool,
}

#[derive(Args)]
pub(super) struct Input {
    /// Scene path, or - for stdin
    pub file: PathBuf,
    /// Apply a repeatable edit. Only patch saves it
    #[arg(short, long, value_name = "ID.KEY=VALUE")]
    pub set: Vec<String>,
}

#[derive(Args)]
pub(super) struct FileOutput {
    /// Destination file
    #[arg(short, long, value_name = "OUTPUT")]
    pub out: PathBuf,
    /// Replace an existing output file
    #[arg(long)]
    pub force: bool,
}

#[derive(Args, Default)]
pub(super) struct Camera {
    /// Override the frame size, e.g. 600x400
    #[arg(long, value_name = "WIDTHxHEIGHT")]
    pub size: Option<String>,
    /// Use the reverse camera
    #[arg(long)]
    pub reverse: bool,
    /// Isolate the effect on clear RGBA
    #[arg(long)]
    pub transparent: bool,
    /// Motion blur samples per frame, 1 to 16
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=16))]
    pub samples: u32,
    /// Exposure as a fraction of one frame, 0 to 1
    #[arg(long, default_value_t = 0.55)]
    pub shutter: f32,
}

#[derive(Args)]
pub(super) struct Visual {
    #[command(flatten)]
    pub input: Input,
    #[command(flatten)]
    pub camera: Camera,
}

#[derive(Args)]
pub(super) struct Times {
    /// Up to 64 times, e.g. 0,hit,31f..36f,end. Omit for auto
    #[arg(short, long, value_delimiter = ',', value_name = "TIMES")]
    pub at: Vec<String>,
}

#[derive(Args)]
pub(super) struct Bundle {
    #[command(flatten)]
    pub visual: Visual,
    /// New or empty directory for images and a JSON manifest
    #[arg(short, long, value_name = "DIR")]
    pub out: PathBuf,
    /// Include the mixed stereo soundtrack
    #[arg(long)]
    pub wav: bool,
}

#[derive(Subcommand)]
pub(super) enum Work {
    /// Check scene structure and asset paths. Add --audio to mix and check tails
    #[command(
        after_help = "Examples with the strike preset\n  fx check shot.fx --ids\n  fx check shot.fx --show blade\n  fx check shot.fx --show hit.at,blade.width,knock.pan\n  fx check shot.fx --audio -s hit.at=420ms -s blade.bend=2.5\n  fx new | fx check -\n\n--show reads source values. A null value uses the default. Try fx spec slash.\nChecks include mesh data. Add --audio to decode WAVs and check tails.\nFor a cut tail, lengthen scene.dur or shorten the cue or decay. See fx inspect."
    )]
    Check {
        #[command(flatten)]
        input: Input,
        /// Mix in memory and report levels and trimmed cue IDs
        #[arg(long)]
        audio: bool,
        /// Include editable IDs and their kinds
        #[arg(long)]
        ids: bool,
        /// Read rows (ID) or settings with limits (ID.KEY), comma-separated
        #[arg(long, value_name = "ID[.KEY],...", conflicts_with_all = ["audio", "ids"])]
        show: Option<String>,
    },
    /// Render one PNG, defaulting to hit or the first effect peak
    #[command(
        after_help = "Examples with the strike preset\n  fx frame shot.fx --at hit+25ms -o contact.png\n  fx frame shot.fx -a 30f -s blade.color=#3af --size 600x400 --samples 4 -o cut.png\n\nUse fx check FILE for marks and fx spec samples for exposure timing."
    )]
    Frame {
        #[command(flatten)]
        visual: Visual,
        /// Seconds, milliseconds, frames or a mark with offset, e.g. hit+2f
        #[arg(short, long, value_name = "TIME")]
        at: Option<String>,
        #[command(flatten)]
        file: FileOutput,
    },
    /// Make a PNG contact sheet
    #[command(
        after_help = "Examples\n  fx sheet shot.fx -o timeline.png\n  fx sheet shot.fx -a 0,hit-2f,hit,hit+3f,end --size 480x320 -o beats.png\n\nFrame ranges like 28f..32f include both ends. See fx spec samples."
    )]
    Sheet {
        #[command(flatten)]
        visual: Visual,
        #[command(flatten)]
        times: Times,
        #[command(flatten)]
        file: FileOutput,
    },
    /// Inspect key frames, a reverse view, audio levels and timing
    #[command(
        after_help = "Examples\n  fx inspect shot.fx -o review\n  fx inspect shot.fx -a hit-2f,hit,hit+4f --reverse -o alternate\n\nOpen sheet, peak (strongest sample), sound chart and mix when present.\nSee report.json for metrics and flags. For audio alone use fx check FILE --audio."
    )]
    Inspect {
        #[command(flatten)]
        visual: Visual,
        #[command(flatten)]
        times: Times,
        /// New or empty directory for the review files and report.json
        #[arg(short, long, value_name = "DIR")]
        out: PathBuf,
    },
    /// Compare two shots or use -s to try edits. Overrides affect B only
    #[command(
        after_help = "Examples with the strike preset\n  fx compare shot.fx -s blade.width=.55 -a 28f..32f,hit+6f -o wider\n  fx compare shot.fx -s knock.gain_db=-8 --all-frames --size 360x240\n\nSampled mode requires -o. Open compare.png and report.json. Inclusive ranges\nuse FILE's clock and both shots share its view. Sound-only shots get waveforms.\n--all-frames compares RGBA and stereo PCM24 at matched fps and duration.\nMatch sizes and backgrounds or override with --size and --transparent.\nJSON only. Optional -o saves report.json. Direct command or session only."
    )]
    Compare {
        #[command(flatten)]
        visual: Visual,
        /// Second scene. If omitted, use FILE with the supplied -s edits
        #[arg(value_name = "B")]
        other: Option<PathBuf>,
        /// Up to 64 times from FILE, e.g. 0,hit,31f..36f,end
        #[arg(short, long, value_delimiter = ',', value_name = "TIMES")]
        at: Vec<String>,
        /// Verify every frame without a sheet or media files
        #[arg(long, conflicts_with = "at")]
        all_frames: bool,
        /// New or empty directory (optional with --all-frames)
        #[arg(
            short,
            long,
            value_name = "DIR",
            required_unless_present = "all_frames"
        )]
        out: Option<PathBuf>,
    },
    /// Mix a 48 kHz stereo WAV, optionally exporting aligned cue stems
    #[command(
        after_help = "Examples\n  fx audio shot.fx -o mix.wav --stems layers\n  fx audio shot.fx -s knock.gain_db=-7 -o softer.wav\n\nThe master is limited 24-bit PCM. Stems are aligned, pre-limiter float32 WAVs."
    )]
    Audio {
        #[command(flatten)]
        input: Input,
        #[command(flatten)]
        file: FileOutput,
        /// New or empty directory for one WAV per active cue
        #[arg(long, value_name = "DIR")]
        stems: Option<PathBuf>,
    },
    /// Stream AVI, APNG, GIF or (with FFmpeg) MP4, WebM or MOV
    #[command(
        after_help = "Examples\n  fx render shot.fx -o shot.avi\n  fx render shot.fx --transparent --samples 4 -o cut.apng\n  fx render shot.fx --size 600x400 -o shot.mp4\n\nAVI and MP4 are opaque. APNG, MOV and WebM preserve alpha. GIF dithers it.\nFor MP4, WebM or MOV set FX_FFMPEG or put ffmpeg on PATH."
    )]
    Render {
        #[command(flatten)]
        visual: Visual,
        #[command(flatten)]
        file: FileOutput,
        /// Omit sound. GIF and APNG are always silent
        #[arg(long)]
        silent: bool,
    },
    /// Export numbered PNGs with frame timing and events
    #[command(alias = "frames")]
    #[command(
        after_help = "Examples\n  fx sequence shot.fx -o frames --transparent --wav\n  fx sequence shot.fx --size 450x300 -s scene.fps=24 -o proofs"
    )]
    Sequence(Bundle),
    /// Pack transparent tiles with UVs and events. Default tile size 192x128
    #[command(
        after_help = "Examples\n  fx atlas shot.fx -o game --wav\n  fx atlas shot.fx --size 192x128 --columns 8 --padding 2 -o tiles\n\nUV rectangles use a top-left origin and exclude the padding. Reduce --size\nor scene.fps if the sheet exceeds the export limit."
    )]
    Atlas {
        #[command(flatten)]
        bundle: Bundle,
        /// Number of tiles per row. Auto fits a near-square texture
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=1024))]
        columns: Option<u32>,
        /// Edge extrusion in pixels around each tile
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(0..=32))]
        padding: u32,
    },
}
