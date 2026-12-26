//! The same native command implementations serve one-shot and warm execution.
mod args;
mod assembly;
mod check;
mod export;
pub(crate) use export::{Export, Frames};
mod guide;
mod import;
pub(crate) mod layers;
mod output;
mod project;
mod session;
mod shot;
#[cfg(test)]
mod tests;

use crate::review;
use args::{Cli, Command, Input, Work};
use clap::Parser;
use serde_json::{Value, json};
use shot::Shot;
use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};
use strikeframe::{render::Engine, scene::Result};

pub(crate) fn preset_source(name: &str) -> Result<&'static str> {
    guide::preset(name)
}

pub fn run() -> ExitCode {
    let mut argv = std::env::args_os().collect::<Vec<_>>();
    if argv.iter().skip(1).any(|s| s.to_str().is_none()) {
        let _ = writeln!(
            io::stderr(),
            "{}",
            failure("use UTF-8 arguments and output paths")
        );
        return ExitCode::from(2);
    }
    if argv.len() == 1 {
        argv.push("--help".into());
    }
    if argv.get(1).is_some_and(|s| s == "project") {
        project::protect_tuples(&mut argv[2..]);
    }
    // A focused lookup only needs the spec parser. Preserve the executable
    // name in clap's help and errors, even if the binary has been renamed.
    let parsed = if argv.get(1).is_some_and(|s| s == "spec") {
        argv[0].push(" spec");
        argv.remove(1);
        args::Spec::try_parse_from(argv).map(Command::Spec)
    } else {
        Cli::try_parse_from(argv).map(|cli| cli.command)
    };
    let command = match parsed {
        Ok(command) => command,
        Err(e) if !e.use_stderr() => {
            let _ = e.print();
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            let message = e.to_string();
            let _ = writeln!(
                io::stderr(),
                "{}",
                failure(message.trim().trim_start_matches("error: "))
            );
            return ExitCode::from(2);
        }
    };
    let result = match command {
        Command::Batch(cmd) => cmd.run(),
        Command::Session {
            file,
            journal,
            resume,
        } => session::start(file.as_deref(), journal.as_deref(), resume.as_deref()),
        Command::New {
            preset, out: None, ..
        } => guide::preset(&preset).and_then(|text| {
            let mut out = io::stdout().lock();
            out.write_all(text.as_bytes())
                .and_then(|_| out.flush())
                .map_err(|e| e.to_string())
        }),
        cmd => {
            let spec = matches!(cmd, Command::Spec(_));
            match dispatch(cmd) {
                Ok(reply) if spec && reply.get("error").is_some() => {
                    let _ = respond(&mut io::stderr().lock(), reply);
                    return ExitCode::FAILURE;
                }
                result => result.and_then(|v| respond(&mut io::stdout().lock(), v)),
            }
        }
    };
    if let Err(e) = result {
        let _ = writeln!(io::stderr(), "{}", failure(&e));
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn failure(error: &str) -> Value {
    if error.contains("unknown id '") {
        json!({"error":error,"hint":"Use fx check FILE --ids or check --ids in a session"})
    } else if error.contains("unknown timing mark '") {
        json!({"error":error,"hint":"Use fx check FILE for marks or try a frame number like 0f"})
    } else {
        guide::diagnostic(error).unwrap_or_else(|| json!({"error":error}))
    }
}

fn respond(out: &mut impl Write, mut value: Value) -> Result<()> {
    compact(&mut value);
    writeln!(out, "{value}")
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}

// Scene and engine measurements use f32. Keep their JSON concise without
// rounding integer IDs or losing resolution for very short sub-frame offsets.
fn compact(val: &mut Value) {
    match val {
        Value::Object(map) => map.values_mut().for_each(compact),
        Value::Array(items) => items.iter_mut().for_each(compact),
        Value::Number(n) if n.is_f64() => {
            let v = n.as_f64().unwrap();
            if (v as f32) as f64 == v {
                *val = serde_json::from_str(&(v as f32).to_string()).unwrap_or(json!(v));
            }
        }
        _ => {}
    }
}

fn dispatch(command: Command) -> Result<Value> {
    match command {
        Command::Pass(pass) => pass.run(),
        Command::List => Ok(guide::list()),
        Command::Spec(query) => guide::spec(&query.topics, query.keys),
        Command::Project(query) => query.run(),
        Command::AssetInfo { path } => strikeframe::render::asset_info(&path),
        Command::Assemble(assembly) => assembly.run(),
        Command::Import(import) => import.run(),
        Command::Layers(layers) => layers.run(),
        Command::New {
            preset,
            out: Some(out),
            force,
        } => {
            let text = guide::preset(&preset)?;
            output::save(&out, text, force, &[])?;
            Ok(json!({"out":out,"preset":preset}))
        }
        Command::Patch {
            input,
            mut edits,
            write,
        } => {
            edits.extend(input.set);
            if edits.is_empty() {
                return Err("patch needs an edit, e.g. blade.width=.55".into());
            }
            Shot::read(&input.file, &edits)?.write(&write)
        }
        Command::Work(work) => work.execute(&mut Engine::new(), None),
        _ => Err("this command requires a text stream".into()),
    }
}

#[derive(Parser)]
#[command(name = "fx")]
struct Operation {
    #[command(subcommand)]
    work: Work,
}

/// Execute an export, review or check without spawning a process or printing.
/// Arguments start with the verb. An input of "-" consumes standard input.
pub fn execute_work(engine: &mut Engine, args: &[String]) -> Result<Value> {
    parse_work(args)?.execute(engine, None)
}

fn parse_work(args: &[String]) -> Result<Work> {
    Operation::try_parse_from(std::iter::once("fx").chain(args.iter().map(String::as_str)))
        .map(|o| o.work)
        .map_err(|e| e.to_string().trim().to_owned())
}

impl Work {
    fn input(&self) -> &Input {
        match self {
            Self::Check { input, .. } | Self::Audio { input, .. } => input,
            Self::Frame { visual, .. }
            | Self::Sheet { visual, .. }
            | Self::Inspect { visual, .. }
            | Self::Compare { visual, .. }
            | Self::Render { visual, .. } => &visual.input,
            Self::Sequence(b) | Self::Atlas { bundle: b, .. } => &b.visual.input,
        }
    }

    fn execute(self, engine: &mut Engine, current: Option<&Shot>) -> Result<Value> {
        let input = self.input();
        let compare = matches!(self, Self::Compare { .. });
        let edits: &[String] = if compare { &[] } else { &input.set };
        let loaded;
        let shot = match current {
            Some(s) if edits.is_empty() => s,
            Some(s) => {
                loaded = s.variant(edits)?;
                &loaded
            }
            None => {
                loaded = Shot::read(&input.file, edits)?;
                &loaded
            }
        };
        let s = &shot.scene;
        match &self {
            Self::Check {
                audio, ids, show, ..
            } => check::run(shot, *audio, *ids, show.as_deref()),
            Self::Frame { visual, at, file } => {
                let view = visual.camera.view(s, false, edits)?;
                let t = at
                    .as_deref()
                    .map(|m| shot.time(m))
                    .transpose()?
                    .unwrap_or_else(|| shot.default_time());
                output::prepare(&file.out, &["png"], file.force, &shot.inputs())?;
                let rgba = engine.frame(s, t, view)?;
                let (w, h) = view.size;
                strike_media::png(&file.out, w, h, &rgba)?;
                Ok(json!({"out":file.out,"at":t,"size":[w,h],"metrics":engine.metrics(&rgba)?}))
            }
            Self::Sheet {
                visual,
                times,
                file,
            } => {
                let view = visual.camera.view(s, false, edits)?;
                let times = review::times(s, &times.at, s.duration)?;
                output::prepare(&file.out, &["png"], file.force, &shot.inputs())?;
                review::sheet(engine, s, view, &file.out, &times)
            }
            Self::Inspect { visual, times, out } => {
                let view = visual.camera.view(s, false, edits)?;
                let times = review::times(s, &times.at, s.duration)?;
                output::empty_dir(out)?;
                review::inspect(engine, s, view, out, &times)
            }
            Self::Compare {
                visual,
                other,
                at,
                all_frames,
                out,
            } => {
                if other.as_deref() == Some(Path::new("-"))
                    && (current.is_some() || input.file == Path::new("-"))
                {
                    return Err(
                        "stdin can only supply one scene and cannot be used during a session"
                            .into(),
                    );
                }
                if input
                    .set
                    .iter()
                    .any(|e| e.starts_with("scene.size=") || e.starts_with("scene.bg="))
                {
                    return Err(
                        "compare uses a shared view. Choose --size or --transparent for both shots"
                            .into(),
                    );
                }
                let b = match other {
                    Some(path) => Shot::read(path, &input.set)?,
                    None if input.set.is_empty() => {
                        return Err("compare needs a second FILE or one or more -s edits".into());
                    }
                    None => shot.variant(&input.set)?,
                };
                let view = visual.camera.view(s, false, edits)?;
                if *all_frames {
                    if s.fps != b.scene.fps || s.duration != b.scene.duration {
                        return Err(format!(
                            "--all-frames needs matching fps and duration ({} fps, {}s vs {} fps, {}s). Remove --all-frames and use -o DIR for sampled compare",
                            s.fps, s.duration, b.scene.fps, b.scene.duration
                        ));
                    }
                    if s.size != b.scene.size && visual.camera.size.is_none() {
                        return Err("frame sizes differ. Set a shared --size WIDTHxHEIGHT".into());
                    }
                    if s.bg != b.scene.bg && !visual.camera.transparent {
                        return Err(
                            "backgrounds differ. Match scene.bg or compare --transparent".into(),
                        );
                    }
                    if let Some(dir) = out {
                        output::empty_dir(dir)?;
                    }
                    return review::compare_all(engine, s, &b.scene, view, out.as_deref());
                }
                let times = review::times(s, at, s.duration.max(b.scene.duration))?;
                let out = out.as_ref().ok_or("sampled compare needs -o DIR")?;
                output::empty_dir(out)?;
                review::compare(engine, s, &b.scene, view, out, &times)
            }
            Self::Audio { file, stems, .. } => export::audio(shot, file, stems.as_deref()),
            Self::Render {
                visual,
                file,
                silent,
            } => export::movie(
                engine,
                shot,
                visual.camera.view(s, false, edits)?,
                file,
                *silent,
            ),
            Self::Sequence(b) => export::bundle(engine, s, b, None),
            Self::Atlas {
                bundle,
                columns,
                padding,
            } => export::bundle(engine, s, bundle, Some((*columns, *padding))),
        }
    }
}
