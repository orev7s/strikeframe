//! A line-oriented editing loop. No subprocesses, prompts or hidden saves.
use super::{args, failure, guide, parse_work, respond, shot::Shot};
use clap::Parser;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    io::{BufRead, Write},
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

struct Session {
    active: Rc<Shot>,
    saved: String,
    history: VecDeque<Rc<Shot>>,
    future: Vec<Rc<Shot>>,
    checkpoints: BTreeMap<String, Rc<Shot>>,
    engine: Engine,
}

impl Session {
    fn change(&mut self, next: Rc<Shot>) {
        if self.history.len() == LIMIT {
            self.history.pop_front();
        }
        self.history
            .push_back(std::mem::replace(&mut self.active, next));
        self.future.clear();
    }

    fn handle(&mut self, parts: &[String]) -> Result<Value> {
        let verb = parts[0].as_str();
        let args = &parts[1..];
        let shot = &self.active;
        match (verb, args) {
            ("help", []) => Ok(json!({
                "read":"check [--ids] [--audio] | show [ID] | spec [KIND] | list",
                "edit":"set ID.KEY=VALUE ... | checkpoint NAME | rollback NAME | undo | redo",
                "preview":"frame -a hit -o shot.png | inspect -o DIR | compare -s ID.KEY=VALUE -o DIR",
                "export":"sheet | render | sequence | atlas | audio. Use normal fx arguments, omitting the input file.",
                "save":"write -o FILE.fx [--force] | write --in-place",
                "session":"refresh clears cached media. quit or EOF ends the session without saving."
            })),
            ("list", []) => Ok(guide::list()),
            ("spec", [] | [_]) => guide::spec(args.first().map(String::as_str)),
            ("show", []) => Ok(json!({"source":shot.doc.text()})),
            ("show", [id]) => super::check::show(shot, id),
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
            ("refresh", []) => {
                self.engine.clear();
                Ok(json!({"refresh":true}))
            }
            ("write", _) => {
                let save = SaveLine::try_parse_from(parts)
                    .map_err(|e| e.to_string().trim().to_owned())?
                    .dest;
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
                parse_work(&argv)?.execute(&mut self.engine, Some(shot))
            }
            ("quit", []) => Ok(json!({"quit":true})),
            _ => Err(format!(
                "invalid command or arguments for '{verb}'. Type help for session syntax"
            )),
        }
    }
}

pub(super) fn run(path: &Path, input: impl BufRead, mut out: impl Write) -> Result<()> {
    if path == Path::new("-") {
        return Err("session needs a scene file. Stdin carries the commands".into());
    }
    let active = Rc::new(Shot::read(path, &[])?);
    let mut session = Session {
        saved: active.doc.text(),
        active,
        history: VecDeque::new(),
        future: vec![],
        checkpoints: BTreeMap::new(),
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
