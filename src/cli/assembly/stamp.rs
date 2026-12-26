use super::{Assets, Member, Result, Scene, Shot};
use std::collections::HashMap;
use strikeframe::scene::Row;

impl Member<'_> {
    pub(super) fn id(&self, id: &str) -> String {
        if self.name.is_empty() {
            id.to_owned()
        } else {
            format!("{}_{id}", self.name)
        }
    }

    fn time(&self, raw: &str, scene: &Scene) -> Result<String> {
        let group = self.name;
        let base = raw.split(['+', '-']).next().unwrap();
        if scene.marks.contains_key(base) {
            return Ok(self.id(raw));
        }
        // 'end' belongs to this input, even if a later input runs longer.
        let local = if base == "end" {
            format!("{}s", scene.time(raw)?)
        } else {
            raw.to_owned()
        };
        Ok(if local == "0" {
            group.to_owned()
        } else if local.starts_with(['-', '+']) {
            format!("{group}{local}")
        } else {
            format!("{group}+{local}")
        })
    }

    // Rewrite by parameter type, never by searching for ID substrings. In
    // particular 'abc' can be both a point name and a literal RGB value.
    fn value(&self, key: &str, raw: &str, scene: &Scene) -> Result<String> {
        if !self.name.is_empty() {
            match key {
                "at" => return self.time(raw, scene),
                "pos" | "from" | "to" | "direction"
                    if !raw.contains(',')
                        && !matches!(
                            raw,
                            "actor" | "target" | "center" | "floor" | "foot" | "base"
                        ) =>
                {
                    return Ok(self.id(raw));
                }
                "mask" => {
                    let id = raw.strip_prefix('!').unwrap_or(raw);
                    if !matches!(id, "actor" | "target" | "floor" | "cast") {
                        return Ok(format!("{}{}", &raw[..raw.len() - id.len()], self.id(id)));
                    }
                }
                _ => (),
            }
        }
        Ok(raw.to_owned())
    }

    pub(super) fn stamp(
        &self,
        shot: &Shot,
        assets: &mut Assets,
        header: &mut Option<Row>,
        body: &mut String,
    ) -> Result<()> {
        let named = !self.name.is_empty();
        let scene = &shot.scene;
        let vars: HashMap<_, _> = shot
            .doc
            .rows
            .iter()
            .filter(|r| r.kind == "let")
            .map(|r| (r.id.as_str(), r.args["value"].as_str()))
            .collect();
        let mut used = HashMap::new();
        let mut rows = shot.doc.rows.clone();
        for row in rows.iter_mut().filter(|r| r.kind != "let") {
            match row.kind.as_str() {
                "scene" if header.is_some() => continue,
                "scene" if named => {
                    row.args.insert("name".into(), "Assembly".into());
                    row.args.remove("dur");
                }
                "scene" | "point" | "mark" | "plate" => (),
                _ if named => {
                    // Implicit seeds depend on the original ID and scene seed.
                    if row.value("seed").is_none() {
                        row.args
                            .insert("seed".into(), row.seed(scene.seed)?.to_string());
                    }
                    row.args.entry("at".into()).or_insert_with(|| "0".into());
                }
                _ => (),
            }
            for (key, value) in &mut row.args {
                // The original document has compiled, so the chain is finite.
                let mut raw = value.as_str();
                let mut leaf = None;
                while let Some(var) = raw.strip_prefix('$') {
                    let (id, next) = vars.get_key_value(var).ok_or("unknown variable")?;
                    raw = next;
                    leaf = Some(*id);
                    if let Some(alias) = raw.strip_prefix('$') {
                        used.insert(*id, format!("${}", self.id(alias)));
                    }
                }
                let replacement = if key == "path" {
                    assets.register(scene, &row.kind, raw)?
                } else {
                    self.value(key, raw, scene)?
                };
                if let Some(id) = leaf {
                    if let Some(other) = used.get(id)
                        && other != &replacement
                    {
                        // A let can supply both a relative time and a duration.
                        // Only the time needs rebasing. Inline the second use.
                        if key == "path" {
                            return Err(format!(
                                "{id}: use a dedicated variable for an asset path"
                            ));
                        }
                        *value = replacement;
                    } else {
                        used.insert(id, replacement);
                        *value = format!("${}", self.id(&value[1..]));
                    }
                } else {
                    *value = replacement;
                }
            }
            if row.kind == "scene" {
                *header = Some(row.clone());
            }
        }
        if named {
            body.push_str(&format!("\nmark {} {}\n", self.name, self.start));
        }
        for mut row in rows.into_iter().skip(1) {
            // Drop unused lets as well as source comments. Saved pass scenes
            // may retain old, absolute asset paths in now-unused declarations.
            if row.kind == "let" {
                let Some(value) = used.remove(row.id.as_str()) else {
                    continue;
                };
                row.args.insert("value".into(), value);
            }
            row.id = self.id(&row.id);
            body.push_str(&row.format_line());
            body.push('\n');
            if body.len() > 1_048_576 {
                return Err("assembled scene exceeds 1 MiB".into());
            }
        }
        Ok(())
    }
}
