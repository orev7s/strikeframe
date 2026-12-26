//! Plans deliberately have no wildcard, shell or general file arguments.
use super::Result;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use strikeframe::scene::{Document, Scene, split};

pub(super) struct Pass {
    pub name: String,
    pub steps: Vec<Step>,
}

#[derive(Clone)]
pub(super) struct Step {
    pub proof: bool,
    pub line: usize,
    pub verb: String,
    pub out: Option<String>,
    pub stems: Option<String>,
    pub edits: Vec<String>,
    pub flags: Vec<String>,
}

impl Pass {
    pub fn dir(&self, index: usize) -> String {
        format!("{:03}-{}", index + 1, self.name)
    }

    fn finish(&mut self, explicit_preview: bool) -> Result<()> {
        let last = self
            .steps
            .last()
            .ok_or_else(|| format!("empty pass '{}'", self.name))?;
        // An audio-only, edit-only or delivery pass also gets a visible proof.
        let current = &self.steps[self
            .steps
            .iter()
            .rposition(|s| s.verb == "set")
            .map_or(0, |i| i + 1)..];
        if explicit_preview && current.iter().any(Step::is_preview) {
            return Ok(());
        }
        let visual = current
            .iter()
            .rev()
            .find(|s| !matches!(s.verb.as_str(), "audio" | "check"));
        if !visual.is_some_and(Step::is_preview) {
            let audio = current.iter().rev().find(|s| s.verb == "audio");
            let auto = if visual.is_none() && audio.is_some() {
                "inspect -o preview"
            } else {
                "sheet -o preview.png"
            };
            let mut proof = Step::parse(last.line, split(auto)?)?;
            proof.proof = true;
            let step = visual.or(audio).unwrap_or(last);
            if step.verb != "set" {
                proof.edits = step.edits.clone();
                let mut args = step.flags.iter();
                while let Some(flag) = args.next() {
                    match flag.as_str() {
                        "--size" | "--samples" | "--shutter" => proof
                            .flags
                            .extend([flag.clone(), args.next().unwrap().clone()]),
                        "--transparent" | "--reverse" => proof.flags.push(flag.clone()),
                        _ => {}
                    }
                }
                if step.verb == "atlas" && !proof.flags.iter().any(|s| s == "--transparent") {
                    proof.flags.push("--transparent".into());
                }
            }
            self.steps.push(proof);
        }
        Ok(())
    }
}

fn filename(name: &str) -> Result<String> {
    // Keep paths portable. Each operation owns a separate directory.
    if name.is_empty()
        || name.starts_with(['.', '-'])
        || name.ends_with(['.', ' '])
        || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || name.contains(char::is_control)
        || ["result.json", "scene.fx", "before.fx", "receipt.json"]
            .iter()
            .any(|s| name.eq_ignore_ascii_case(s))
    {
        return Err(format!("use a plain output name, e.g. hit.png (got '{name}')").into());
    }
    Ok(name.to_string())
}

impl Step {
    pub fn dir(&self, index: usize) -> String {
        format!("{:03}-{}", index + 1, self.verb)
    }

    pub fn variant(&self, doc: &Document) -> Result<Document> {
        doc.patch(&self.edits)
            .map_err(|e| format!("plan line {}: {e}", self.line).into())
    }

    fn is_preview(&self) -> bool {
        matches!(
            self.verb.as_str(),
            "frame" | "sheet" | "inspect" | "compare"
        )
    }

    pub fn uses_png_spool(&self) -> bool {
        matches!(self.verb.as_str(), "render" | "sequence" | "atlas")
    }

    pub fn layers(&self, doc: &Document, out: &Path) -> Result<crate::cli::layers::Export> {
        crate::cli::layers::Export::planned(doc, &self.flags, &self.edits, out)
            .map_err(|e| format!("plan line {} (layers): {e}", self.line).into())
    }

    pub fn export(&self, scene: &Scene, out: &Path) -> Result<crate::cli::Export> {
        let mut args = vec![self.verb.clone(), "scene.fx".into()];
        args.extend_from_slice(&self.flags);
        args.extend(["--out".into(), out.to_string_lossy().into_owned()]);
        crate::cli::Export::parse(&args, scene, &self.edits)
            .map_err(|e| format!("plan line {}: {e}", self.line).into())
    }

    // Review times depend on the proposed edit, even if the command itself
    // has no overrides. Sampled compare measures both shots on A's clock.
    fn validate_review(&self, before: &Document, after: &Document) -> Result<()> {
        let mut at = Vec::new();
        let mut flags = self.flags.iter();
        while let Some(flag) = flags.next() {
            match flag.as_str() {
                "--at" => {
                    let value = flags.next().unwrap();
                    if self.verb == "frame" {
                        if !at.is_empty() || value.contains("..") {
                            return Err("frame needs one time".into());
                        }
                        at.push(value.clone());
                    } else {
                        at.extend(value.split(',').map(str::to_owned));
                    }
                }
                "--size" => {
                    strikeframe::scene::size(flags.next().unwrap())?;
                }
                "--samples" => {
                    if !(1..=16).contains(&flags.next().unwrap().parse::<u32>()?) {
                        return Err("--samples must be 1..16".into());
                    }
                }
                "--shutter" => {
                    if !(0.0..=1.0).contains(&flags.next().unwrap().parse::<f32>()?) {
                        return Err("--shutter must be 0..1".into());
                    }
                }
                "--transparent" | "--reverse" => {}
                _ => return Err(format!("unexpected {flag} for {}", self.verb).into()),
            }
        }
        if !at.is_empty() {
            let scene = Scene::compile(after, Path::new("."))?;
            if self.verb == "compare" {
                let a = Scene::compile(before, Path::new("."))?;
                crate::review::times(&a, &at, a.duration.max(scene.duration))?;
            } else {
                crate::review::times(&scene, &at, scene.duration)?;
            }
        }
        Ok(())
    }

    fn parse(line: usize, tokens: Vec<String>) -> Result<Self> {
        let mut args = tokens.into_iter();
        let verb = args.next().unwrap();
        let default = match verb.as_str() {
            "set" | "check" => None,
            "frame" => Some("frame.png"),
            "sheet" => Some("sheet.png"),
            "inspect" => Some("review"),
            "compare" => Some("delta"),
            "audio" => Some("mix.wav"),
            "render" => Some("movie.avi"),
            "sequence" => Some("frames"),
            "atlas" => Some("atlas"),
            "layers" => Some("layers"),
            _ => return Err(format!("unknown command '{verb}'. See fx help run").into()),
        };
        let mut step = Self {
            proof: false,
            line,
            verb,
            out: None,
            stems: None,
            edits: vec![],
            flags: vec![],
        };
        let verb = step.verb.as_str();
        if verb == "set" {
            step.edits.extend(args);
        } else {
            let mut seen = HashSet::new();
            while let Some(arg) = args.next() {
                let key = match arg.as_str() {
                    "-o" => "--out",
                    "-a" => "--at",
                    "-s" => "--set",
                    key => key,
                };
                if !matches!(key, "--at" | "--set") && !seen.insert(key.to_owned()) {
                    return Err(format!("duplicate {key}").into());
                }
                let mut value = || {
                    args.next()
                        .filter(|a| !a.starts_with('-'))
                        .ok_or_else(|| format!("{key} needs a value"))
                };
                match key {
                    "--out" if default.is_some() => step.out = Some(filename(&value()?)?),
                    "--stems" if verb == "audio" => step.stems = Some(filename(&value()?)?),
                    "--set" => step.edits.push(value()?),
                    "--audio" | "--ids" if verb == "check" => step.flags.push(key.to_owned()),
                    "--all-frames" if verb == "layers" => step.flags.push(key.to_owned()),
                    "--frames" if verb == "layers" => step.flags.extend([key.to_owned(), value()?]),
                    "--size" | "--samples" | "--shutter" | "--at" | "--columns" | "--padding"
                        if !matches!(verb, "check" | "audio") =>
                    {
                        step.flags.extend([key.to_owned(), value()?])
                    }
                    "--reverse" | "--transparent" | "--silent" | "--wav"
                        if !matches!(verb, "check" | "audio") =>
                    {
                        step.flags.push(key.to_owned())
                    }
                    _ => return Err(format!(
                        "unexpected '{arg}' for {verb}. Omit the input and use separate flag values"
                    )
                    .into()),
                }
            }
        }
        if matches!(verb, "set" | "compare") && step.edits.is_empty() {
            return Err(format!(
                "{verb} needs edits, e.g. set blade.width=.6 or compare -s blade.width=.6"
            )
            .into());
        }
        if step.out.is_none() {
            step.out = default.map(str::to_owned);
        }
        if let Some(name) = &step.out {
            let suffix = match verb {
                "audio" => ".wav",
                "sheet" | "frame" => ".png",
                _ => "",
            };
            if !name.to_ascii_lowercase().ends_with(suffix) {
                return Err(format!("{verb} needs a {suffix} output").into());
            }
            if step
                .stems
                .as_ref()
                .is_some_and(|s| s.eq_ignore_ascii_case(name))
            {
                return Err("master WAV and --stems need different names".into());
            }
        }
        for (key, option) in [("scene.size=", "--size"), ("scene.bg=", "--transparent")] {
            if step.edits.iter().any(|s| s.starts_with(key))
                && (verb == "compare"
                    || (verb == "atlas" && key == "scene.bg=")
                    || step.flags.iter().any(|s| s == option))
            {
                return Err(format!(
                    "conflicting -s {key} edit for {verb}. Set it in a separate set command"
                )
                .into());
            }
        }
        Ok(step)
    }
}

pub(super) fn parse(text: &str, explicit_preview: bool) -> Result<(PathBuf, Vec<Pass>)> {
    let mut input = None;
    let mut names = HashSet::new();
    let mut passes: Vec<Pass> = vec![];
    for (i, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = i + 1;
        let ctx = |e: String| format!("plan line {line}: {e}");
        let tokens = split(raw).map_err(ctx)?;
        match tokens.as_slice() {
            [] => continue,
            [verb, file] if verb == "input" && input.is_none() && file != "-" => {
                input = Some(PathBuf::from(file))
            }
            _ if input.is_none() => return Err(ctx("start with input FILE.fx".into()).into()),
            [verb, name] if verb == "pass" => {
                if name.is_empty()
                    || name.len() > 64
                    || name.starts_with('-')
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                    || !names.insert(name.clone())
                {
                    return Err(ctx(format!(
                        "use a unique pass name (letters, digits, - or _), got '{name}'"
                    ))
                    .into());
                }
                if let Some(p) = passes.last_mut() {
                    p.finish(explicit_preview)?;
                }
                passes.push(Pass {
                    name: name.clone(),
                    steps: vec![],
                });
            }
            _ => {
                let pass = passes
                    .last_mut()
                    .ok_or_else(|| ctx("expected pass NAME".into()))?;
                pass.steps
                    .push(Step::parse(line, tokens).map_err(|e| ctx(e.to_string()))?);
            }
        }
    }
    passes
        .last_mut()
        .ok_or("expected input FILE.fx and pass NAME")?
        .finish(explicit_preview)?;
    Ok((input.unwrap(), passes))
}

// Run future edits through the same compiler before accepting a job or approval.
pub(super) fn validate(
    mut doc: Document,
    passes: &[Pass],
    mut visit: impl FnMut(&Document) -> Result<()>,
) -> Result<()> {
    visit(&doc)?;
    for step in passes.iter().flat_map(|p| &p.steps) {
        let edited = (!step.edits.is_empty())
            .then(|| step.variant(&doc))
            .transpose()?;
        if let Some(variant) = &edited {
            visit(variant)?;
        }
        let current = edited.as_ref().unwrap_or(&doc);
        if step.verb == "layers" {
            step.layers(current, Path::new(step.out.as_ref().unwrap()))?;
        } else if step.uses_png_spool() {
            // An edit can invalidate a downstream output (clear AVI, too many
            // atlas rows, etc.). Reject it before publishing consent.
            let scene = Scene::compile(current, Path::new("."))?;
            step.export(&scene, Path::new(step.out.as_ref().unwrap()))?;
        } else if step.is_preview() {
            step.validate_review(&doc, current)
                .map_err(|e| format!("plan line {}: {e}", step.line))?;
        } else if step.stems.is_some() && Scene::compile(current, Path::new("."))?.sounds.is_empty()
        {
            return Err(format!("plan line {}: no active cues for --stems", step.line).into());
        }
        if step.verb == "set" {
            doc = edited.unwrap();
        }
    }
    Ok(())
}
