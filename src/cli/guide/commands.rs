//! Use the same option names, aliases, value placeholders and defaults as clap.
//! Build the command tree once on first use, including in long editing sessions.
use crate::cli::args::Cli;
use clap::{Arg, Command, CommandFactory};
use serde_json::{Value, json};
use std::sync::LazyLock;
use strikeframe::scene::Result;

static CLI: LazyLock<Command> = LazyLock::new(Cli::command);

fn children(cmd: &Command) -> String {
    cmd.get_subcommands()
        .map(Command::get_name)
        .collect::<Vec<_>>()
        .join(" ")
}

fn flags(cmd: &Command) -> impl Iterator<Item = (&str, &Arg)> {
    cmd.get_arguments()
        .filter_map(|arg| Some((arg.get_long()?, arg)))
}

pub(super) fn is_list(path: &str) -> bool {
    path.strip_suffix(".flags")
        .unwrap_or(path)
        .split('.')
        .try_fold(&*CLI, |cmd, part| cmd.find_subcommand(part))
        .is_some()
}

fn describe(cmd: &Command, arg: &Arg) -> String {
    let mut text = String::new();
    if let Some(short) = arg.get_short() {
        text.push_str(&format!("-{short} "));
    }
    if arg.get_action().takes_values() {
        if let Some(values) = arg.get_value_names() {
            for name in values {
                text.push_str(&format!("<{name}> "));
            }
        } else {
            text.push_str(&format!("<{}> ", arg.get_id().as_str().to_uppercase()));
        }
    }
    if let Some(help) = arg.get_help() {
        text.push_str(&help.to_string());
    }
    match arg.get_long() {
        Some("size") => text.push_str(" (16..4096 per axis, up to 9 MP)"),
        Some("jobs") if cmd.get_name() != "run" => text.push_str(" (1..32)"),
        Some("padding") => text.push_str(" (0..32)"),
        Some("columns") => text.push_str(" (1..1024)"),
        Some("fps") => text.push_str(" (1..240)"),
        _ => {}
    }
    if let Some(default) = arg.get_default_values().first() {
        text.push_str(&format!(" (default {})", default.to_string_lossy()));
    }
    let conflicts = cmd.get_arg_conflicts_with(arg);
    for (name, other) in flags(cmd) {
        if conflicts.iter().any(|a| a.get_id() == other.get_id())
            || cmd
                .get_arg_conflicts_with(other)
                .iter()
                .any(|a| a.get_id() == arg.get_id())
        {
            text.push_str(&format!(" (excludes --{name})"));
        }
    }
    text
}

pub(super) fn query(path: &str, names: bool) -> Option<Result<Value>> {
    if path == "commands" {
        return Some(Ok(json!(children(&CLI))));
    }
    let mut parts = path.split('.');
    let mut cmd = CLI.find_subcommand(parts.next()?)?;
    let mut selection = None;
    for part in parts {
        if selection.is_some() {
            return Some(Err(format!(
                "unknown command path '{path}'. See fx spec commands"
            )));
        }
        if let Some(child) = cmd.find_subcommand(part) {
            cmd = child;
        } else {
            selection = Some(part);
        }
    }

    // Bare commands list their options. Only expand descriptions on request.
    if selection.is_none() && cmd.has_subcommands() {
        return Some(Ok(json!(children(cmd))));
    }
    let all = || {
        flags(cmd)
            .map(|(name, _)| format!("--{name}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    match selection {
        None => Some(Ok(if names {
            json!(all())
        } else {
            json!({"command":cmd.get_about().map(|s| s.to_string()),"flags":all(),
                "next":format!("fx spec {path}.flags or fx help {}",path.replace('.', " "))})
        })),
        Some("flags") if names => Some(Ok(json!(all()))),
        Some("flags") => {
            let mut info = json!({});
            for (name, arg) in flags(cmd) {
                info[format!("--{name}")] = json!(describe(cmd, arg));
            }
            Some(Ok(info))
        }
        Some(key) => {
            let key = key.trim_start_matches("--");
            let Some((_, arg)) = flags(cmd).find(|(name, _)| *name == key) else {
                let parent = path.rsplit_once('.').unwrap().0;
                return Some(Err(format!(
                    "unknown option '{key}' for {parent}. See fx spec -k {parent}"
                )));
            };
            let mut text = format!("--{key}");
            if !names {
                text.push(' ');
                text.push_str(&describe(cmd, arg));
            }
            Some(Ok(json!(text)))
        }
    }
}
