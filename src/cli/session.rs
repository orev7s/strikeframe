//! A line-oriented editing loop. No subprocesses, prompts or implicit saves.
mod journal;

use super::{args, failure, guide, parse_work, respond, shot::Shot};
use clap::Parser;
use journal::Journal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    io::{self, BufRead, Write},
    path::Path,
    rc::Rc,
};
use strikeframe::{
    render::Engine,
    scene::{Result, split},
};

const LIMIT: usize = 32;

#[derive(Parser)]
#[command(name = "write")]
struct SaveLine {
    #[command(flatten)]
    dest: args::Write,
}

#[derive(Clone, Serialize, Deserialize)]
struct Edits<T = Rc<Shot>> {
    active: T,
    history: VecDeque<T>,
    future: Vec<T>,
    checkpoints: BTreeMap<String, T>,
}

impl Edits {
    fn new(path: &Path) -> Result<Self> {
        if path == Path::new("-") {
            return Err("session needs a scene file. Stdin carries the commands".into());
        }
        Ok(Self {
            active: Rc::new(Shot::read(path, &[])?),
            history: VecDeque::new(),
            future: vec![],
            checkpoints: BTreeMap::new(),
        })
    }

    fn change(&mut self, next: Rc<Shot>) {
        if self.history.len() == LIMIT {
            self.history.pop_front();
        }
        self.history
            .push_back(std::mem::replace(&mut self.active, next));
        self.future.clear();
    }

    fn apply(&mut self, verb: &str, args: &[String]) -> Result<Value> {
        let shot = &self.active;
        match (verb, args) {
            ("set", []) => Err("set needs an edit, e.g. set blade.width=.55".into()),
            ("set", _) => {
                let next = shot.variant(args)?;
                let result = json!({"set":args,"warnings":next.scene.warnings});
                self.change(Rc::new(next));
                Ok(result)
            }
            ("checkpoint", [name]) => {
                if self.checkpoints.contains_key(name) {
                    return Err(format!("checkpoint '{name}' already exists"));
                }
                if self.checkpoints.len() >= LIMIT {
                    return Err(format!("up to {LIMIT} checkpoints per session"));
                }
                self.checkpoints.insert(name.clone(), shot.clone());
                Ok(json!({"checkpoint":name}))
            }
            ("rollback", [name]) => {
                let next = self
                    .checkpoints
                    .get(name)
                    .ok_or_else(|| format!("unknown checkpoint '{name}'"))?;
                self.change(next.clone());
                Ok(json!({"rollback":name}))
            }
            ("undo", []) => {
                let prev = self.history.pop_back().ok_or("nothing to undo")?;
                self.future.push(std::mem::replace(&mut self.active, prev));
                Ok(json!({"undo":true}))
            }
            ("redo", []) => {
                let next = self.future.pop().ok_or("nothing to redo")?;
                self.history
                    .push_back(std::mem::replace(&mut self.active, next));
                Ok(json!({"redo":true}))
            }
            _ => Err(invalid(verb)),
        }
    }
}

fn invalid(verb: &str) -> String {
    format!("invalid command or arguments for '{verb}'. Type help for session syntax")
}

struct Session {
    edits: Edits,
    saved: String,
    journal: Option<Journal>,
    engine: Engine,
}

impl Session {
    fn handle(&mut self, parts: &[String]) -> Result<Value> {
        let verb = parts[0].as_str();
        let args = &parts[1..];
        let shot = &self.edits.active;
        let durable = self.journal.is_some();
        match (verb, args) {
            ("help", []) => Ok(json!({
                "read":"status | check [--ids] [--audio] | show [ID or ID.KEY,...] | spec groups | spec [-k] [TOPIC ...] | list",
                "edit":"set ID.KEY=VALUE ... | checkpoint NAME | rollback NAME | undo | redo",
                "preview":"frame -a hit -o shot.png | inspect -o DIR | compare -s ID.KEY=VALUE -o DIR",
                "export":"sheet | render | sequence | atlas | audio. Use normal fx arguments, omitting the input file.",
                "save":if durable {"write -o FILE.fx [--force]"} else {"write -o FILE.fx [--force] | write --in-place"},
                "session":if durable {"refresh clears cached media. quit or EOF keeps edits in the journal."} else {"refresh clears cached media. quit or EOF drops unsaved edits."}
            })),
            ("list", []) => Ok(guide::list()),
            ("spec", _) => {
                // Hot requests can borrow the existing tokens. Let clap handle
                // reordered options, duplicate flags and malformed arguments.
                let (topics, keys) = match args {
                    [flag, rest @ ..] if matches!(flag.as_str(), "-k" | "--keys") => (rest, true),
                    _ => (args, false),
                };
                if topics.iter().any(|t| t.starts_with('-')) {
                    let query = args::Spec::try_parse_from(parts)
                        .map_err(|e| e.to_string().trim().to_owned())?;
                    guide::spec(&query.topics, query.keys)
                } else {
                    guide::spec(topics, keys)
                }
            }
            ("show", []) => Ok(json!({"source":shot.doc.text()})),
            ("show", [id]) => super::check::show(shot, id),
            ("status", []) => {
                let mut info = json!({
                    "file":shot.path, "undo":self.edits.history.len(), "redo":self.edits.future.len(),
                    "checkpoints":self.edits.checkpoints.keys().collect::<Vec<_>>(),
                });
                if let Some(journal) = &mut self.journal {
                    journal.status(shot, &mut info);
                }
                Ok(info)
            }
            ("set" | "checkpoint" | "rollback" | "undo" | "redo", _) => {
                let Some(journal) = &mut self.journal else {
                    return self.edits.apply(verb, args);
                };
                // This only clones handles to the immutable shots. Install the
                // edit after publishing the complete undo and checkpoint state.
                let mut next = self.edits.clone();
                let mut reply = next.apply(verb, args)?;
                reply["revision"] = json!(journal.commit(&next)?);
                self.edits = next;
                Ok(reply)
            }
            ("refresh", []) => {
                self.engine.clear();
                Ok(json!({"refresh":true}))
            }
            ("write", _) => {
                let save = SaveLine::try_parse_from(parts)
                    .map_err(|e| e.to_string().trim().to_owned())?
                    .dest;
                if let Some(journal) = &mut self.journal {
                    let out = save.out.as_deref().ok_or(
                        "journaled sessions keep the input unchanged. Use write -o FILE.fx",
                    )?;
                    journal.check_copy(shot, out)?;
                }
                if save.in_place {
                    let disk = std::fs::read_to_string(&shot.path)
                        .map_err(|e| super::output::at(&shot.path, e))?;
                    if disk != self.saved {
                        return Err(
                            "source changed on disk during this session. Use write -o FILE.fx"
                                .into(),
                        );
                    }
                }
                let result = shot.write(&save)?;
                if save.in_place {
                    self.saved = shot.doc.text()
                }
                Ok(result)
            }
            (
                "check" | "frame" | "sheet" | "inspect" | "compare" | "render" | "sequence"
                | "frames" | "atlas" | "audio",
                _,
            ) => {
                let mut argv = parts.to_vec();
                // The positional scene is already loaded. Keeping it in argv lets
                // all review/export flags share the exact same Clap definitions.
                argv.insert(1, "<current>".into());
                let work = parse_work(&argv)?;
                if let Some(journal) = &mut self.journal {
                    journal.preflight(shot, &work)?;
                }
                work.execute(&mut self.engine, Some(shot))
            }
            ("quit", []) => Ok(json!({"quit":true})),
            _ => Err(invalid(verb)),
        }
    }
}

pub(super) fn start(
    file: Option<&Path>,
    journal: Option<&Path>,
    resume: Option<&Path>,
) -> Result<()> {
    let input = io::stdin().lock();
    let out = io::stdout().lock();
    let (edits, journal) = match (file, journal, resume) {
        (Some(path), None, None) => return run(path, input, out),
        (Some(path), Some(dir), None) => {
            if path == Path::new("-") {
                return Err("session needs a scene file. Stdin carries the commands".into());
            }
            let edits = Edits::new(&std::path::absolute(path).map_err(|e| e.to_string())?)?;
            let journal = Journal::create(dir, &edits)?;
            (edits, journal)
        }
        (None, None, Some(dir)) => Journal::open(dir)?,
        _ => return Err("use session FILE [--journal DIR] or session --resume DIR".into()),
    };
    serve(edits, Some(journal), input, out)
}

pub(super) fn run(path: &Path, input: impl BufRead, out: impl Write) -> Result<()> {
    serve(Edits::new(path)?, None, input, out)
}

fn serve(
    edits: Edits,
    journal: Option<Journal>,
    input: impl BufRead,
    mut out: impl Write,
) -> Result<()> {
    let mut session = Session {
        saved: if journal.is_none() {
            edits.active.doc.text()
        } else {
            String::new()
        },
        edits,
        journal,
        engine: Engine::new(),
    };
    for line in input.lines() {
        let line = line.map_err(|e| e.to_string())?;
        let (value, done) = match split(&line) {
            Ok(tokens) if tokens.is_empty() => continue,
            Ok(tokens) => {
                let quit = tokens.len() == 1 && tokens[0] == "quit";
                (
                    session.handle(&tokens).unwrap_or_else(|e| failure(&e)),
                    quit,
                )
            }
            Err(e) => (failure(&e), false),
        };
        respond(&mut out, value)?;
        if done {
            break;
        }
    }
    Ok(())
}
