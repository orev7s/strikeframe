//! A line is the unit of change. Untouched lines, spacing and comments round trip.
use super::Result;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug)]
pub struct Row {
    pub line: usize,
    pub kind: String,
    pub id: String,
    pub sound: Option<String>,
    pub args: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub rows: Vec<Row>,
    source: String,
}

pub fn split(line: &str) -> Result<Vec<String>> {
    Ok(tokens(line)?.into_iter().map(|(word, _)| word).collect())
}

// Keep source spans alongside decoded tokens so patches touch only the requested
// values. This lexer is also used by session commands, including quoted paths.
fn tokens(line: &str) -> Result<Vec<(String, std::ops::Range<usize>)>> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut quote = None;
    let mut start = None;
    let mut chars = line.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match quote {
            Some(q) if q == c => quote = None,
            Some(q) if c == '\\' && matches!(chars.peek(),Some((_,ch)) if *ch==q || *ch=='\\') => {
                buf.push(chars.next().unwrap().1);
            }
            Some(_) => buf.push(c),
            None if c.is_whitespace() => {
                if let Some(begin) = start.take() {
                    out.push((std::mem::take(&mut buf), begin..i));
                }
            }
            None if start.is_none() && c == '/' && matches!(chars.peek(), Some((_, '/'))) => break,
            None if start.is_none() && c == '#' && out.is_empty() => break,
            _ => {
                start.get_or_insert(i);
                if c == '"' || c == '\'' {
                    quote = Some(c)
                } else {
                    buf.push(c)
                }
            }
        }
    }
    if quote.is_some() {
        return Err("unclosed quote".into());
    }
    if let Some(begin) = start {
        out.push((buf, begin..line.len()));
    }
    Ok(out)
}

fn quoted(s: &str) -> String {
    if s.is_empty()
        || s.contains(char::is_whitespace)
        || s.contains(['\'', '"', '\\'])
        || s.contains('=')
        || s.starts_with("//")
    {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        s.to_string()
    }
}

pub fn valid_id(s: &str) -> bool {
    s.len() <= 64
        && s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

impl Row {
    fn parse(line: usize, t: &[String]) -> Result<Self> {
        let kind = t[0].as_str();
        let mut i = 2;
        let second = t.get(1).ok_or_else(|| format!("{kind} needs a name"))?;
        if second.trim().is_empty() {
            return Err(format!("{kind} needs a name"));
        }
        let id = if kind == "scene" { "scene" } else { second };
        if !valid_id(id) || (id == "scene" && kind != "scene") {
            return Err(format!(
                "invalid or reserved id '{id}' (use letters, digits and underscores)"
            ));
        }
        let mut args = BTreeMap::new();
        let mut sound = None;
        match kind {
            "scene" => {
                args.insert("name".to_owned(), second.to_owned());
            }
            "sfx" => {
                sound = Some(
                    t.get(i)
                        .ok_or("sfx needs a sound kind, e.g. sfx bass impact")?
                        .clone(),
                );
                i += 1
            }
            "mark" | "point" | "let" => {
                let key = if kind == "mark" {
                    "at"
                } else if kind == "point" {
                    "pos"
                } else {
                    "value"
                };
                let value = t.get(i).ok_or_else(|| format!("{kind} needs a value"))?;
                let value = value.strip_prefix(&format!("{key}=")).unwrap_or(value);
                if value.is_empty() {
                    return Err(format!("{kind} needs a value"));
                }
                args.insert(key.into(), value.to_owned());
                i += 1;
                if i != t.len() {
                    return Err(format!("expected {kind} <id> <value>"));
                }
            }
            _ => {}
        }
        for param in &t[i..] {
            let (k, v) = param
                .split_once('=')
                .ok_or_else(|| format!("expected key=value, got '{param}'"))?;
            if !valid_id(k) || v.is_empty() {
                return Err(format!("invalid argument '{param}'"));
            }
            if args.insert(k.to_owned(), v.to_owned()).is_some() {
                return Err(format!("duplicate key '{k}'"));
            }
        }
        Ok(Self {
            line,
            kind: kind.to_owned(),
            id: id.to_owned(),
            sound,
            args,
        })
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        self.args.get(key).map(String::as_str)
    }

    pub fn format_line(&self) -> String {
        let mut s = if self.kind == "scene" {
            format!("scene {}", quoted(&self.args["name"]))
        } else {
            format!("{} {}", self.kind, self.id)
        };
        if let Some(kind) = &self.sound {
            s.push(' ');
            s.push_str(kind)
        }
        let special = match self.kind.as_str() {
            "scene" => Some("name"),
            "mark" => Some("at"),
            "point" => Some("pos"),
            "let" => Some("value"),
            _ => None,
        };
        if let Some(k) = special
            && k != "name"
        {
            s.push(' ');
            let value = &self.args[k];
            if value.starts_with(&format!("{k}=")) {
                s.push_str(&format!("{k}="));
            }
            s.push_str(&quoted(value))
        }
        for key in ["at", "dur"].into_iter().chain(
            self.args
                .keys()
                .map(String::as_str)
                .filter(|k| !matches!(*k, "at" | "dur")),
        ) {
            if Some(key) == special {
                continue;
            }
            if let Some(value) = self.value(key) {
                s.push_str(&format!(" {key}={}", quoted(value)))
            }
        }
        s
    }
}

impl Document {
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > 1_048_576 {
            return Err("a scene may contain at most 1 MiB of text".into());
        }
        let mut rows = Vec::new();
        let mut ids = HashSet::new();
        if text.contains('\0') {
            return Err("scene contains a NUL byte".into());
        }
        for (n, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = n + 1;
            let words = tokens(raw).map_err(|e| format!("line {line}: {e}"))?;
            if words.len() >= 2
                && words[0].0 == "scene"
                && words[1].0.contains('=')
                && !raw[words[1].1.clone()].starts_with(['\'', '"'])
            {
                return Err(format!(
                    "line {line}: scene needs a name before its options"
                ));
            }
            let t: Vec<_> = words.into_iter().map(|(word, _)| word).collect();
            if t.is_empty() {
                continue;
            }
            let row = Row::parse(line, &t).map_err(|e| format!("line {line}: {e}"))?;
            if !ids.insert(row.id.clone()) {
                return Err(format!("line {line}: duplicate id '{}'", row.id));
            }
            if rows.len() == 256 {
                return Err("limit is 256 scene statements".into());
            }
            rows.push(row);
        }
        if rows.first().is_none_or(|r| r.kind != "scene") {
            return Err("first line must be a scene, e.g. scene \"My shot\" dur=2s".into());
        }
        Ok(Self {
            rows,
            source: text.to_owned(),
        })
    }

    pub fn text(&self) -> String {
        self.source.clone()
    }

    /// Apply an entire change set or return an error without modifying the source.
    /// Values are raw strings (no shell quoting). A single tilde deletes an option.
    pub fn patch(&self, edits: &[String]) -> Result<Self> {
        if edits.is_empty() {
            return Ok(self.clone());
        }
        let mut changes = BTreeMap::new();
        let mut seen = HashSet::new();
        for edit in edits {
            let (path, value) = edit.split_once('=').ok_or("use id.key=value")?;
            let (id, key) = path.split_once('.').ok_or("use id.key=value")?;
            if !valid_id(key)
                || value.is_empty()
                || value.contains(['\r', '\n', '\0'])
                || value.len() > 1_048_576
            {
                return Err(format!("invalid edit '{edit}'"));
            }
            if !seen.insert(path) {
                return Err(format!("duplicate edit '{path}'"));
            }
            let row = self
                .rows
                .iter()
                .find(|r| r.id == id)
                .ok_or_else(|| format!("unknown id '{id}'"))?;
            changes
                .entry(row.line)
                .or_insert_with(Vec::new)
                .push((row, key, value));
        }
        let mut source = String::with_capacity(self.source.len());
        for (n, raw) in self.source.split_inclusive('\n').enumerate() {
            if let Some(edits) = changes.get(&(n + 1)) {
                let line = raw.trim_start_matches('\u{feff}');
                source.push_str(&raw[..raw.len() - line.len()]);
                let mut line = line.to_owned();
                for &(row, k, v) in edits {
                    edit_line(&mut line, row, k, v)?;
                    if line.len() > 1_048_576 {
                        return Err("patched line exceeds 1 MiB".into());
                    }
                }
                source.push_str(&line);
            } else {
                source.push_str(raw)
            }
            if source.len() > 1_048_576 {
                return Err("patched scene exceeds 1 MiB".into());
            }
        }
        let candidate = Self::parse(&source)?;
        super::Scene::compile(&candidate, std::path::Path::new("."))?;
        Ok(candidate)
    }
}

fn edit_line(line: &mut String, row: &Row, key: &str, value: &str) -> Result<()> {
    let words = tokens(line)?;
    let fixed = match row.kind.as_str() {
        "scene" => Some(("name", 1)),
        "mark" => Some(("at", 2)),
        "point" => Some(("pos", 2)),
        "let" => Some(("value", 2)),
        _ => None,
    };
    if let Some((k, i)) = fixed
        && k == key
    {
        if value == "~" {
            return Err(format!("{}.{} is required", row.id, k));
        }
        let (token, span) = &words[i];
        let prefix = if i == 2
            && (token.starts_with(&format!("{k}=")) || value.starts_with(&format!("{k}=")))
        {
            format!("{k}=")
        } else {
            String::new()
        };
        line.replace_range(span.clone(), &format!("{prefix}{}", quoted(value)));
    } else if key == "kind" {
        if fixed.is_some()
            || !valid_id(value)
            || matches!(value, "scene" | "mark" | "point" | "let" | "sfx")
        {
            return Err(
                "kind edits may only change an effect into another of the same class".into(),
            );
        }
        let i = if row.kind == "sfx" { 2 } else { 0 };
        line.replace_range(words[i].1.clone(), value);
    } else {
        if matches!(row.kind.as_str(), "mark" | "let" | "point") {
            return Err(format!("unknown option '{key}' for {}", row.kind));
        }
        let start = if row.kind == "sfx" { 3 } else { 2 };
        let index = words
            .iter()
            .enumerate()
            .skip(start)
            .find(|(_, (word, _))| word.split_once('=').is_some_and(|(k, _)| k == key))
            .map(|(i, _)| i);
        if value == "~" {
            let i = index.ok_or_else(|| format!("no explicit value for {}.{key}", row.id))?;
            line.replace_range(words[i - 1].1.end..words[i].1.end, "");
        } else if let Some(i) = index {
            line.replace_range(words[i].1.clone(), &format!("{key}={}", quoted(value)));
        } else {
            line.insert_str(
                words.last().unwrap().1.end,
                &format!(" {key}={}", quoted(value)),
            );
        }
    }
    Ok(())
}
