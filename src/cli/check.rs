//! Keep validation cheap. Compile once and only mix when requested.
use super::{guide, shot::Shot};
use crate::review;
use serde_json::{Value, json};
use strikeframe::scene::Result;

pub(super) fn show(shot: &Shot, query: &str) -> Result<Value> {
    if !query.contains([',', '.']) {
        return setting(shot, query);
    }
    let mut reply = json!({});
    for name in query.split(',').map(str::trim) {
        if name.is_empty() {
            return Err("empty query. Try --show blade,knock.pan".into());
        }
        if reply.get(name).is_none() {
            reply[name] = setting(shot, name)?;
        }
    }
    Ok(reply)
}

fn setting(shot: &Shot, query: &str) -> Result<Value> {
    let (id, key) = query
        .split_once('.')
        .map_or((query, None), |(id, k)| (id, Some(k)));
    let row = shot
        .doc
        .rows
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| format!("unknown id '{id}'"))?;
    if let Some(key) = key {
        let kind = row
            .sound
            .as_ref()
            .map_or_else(|| row.kind.clone(), |name| format!("sfx.{name}"));
        let spec = guide::lookup(&format!("{kind}.{key}"))?;
        let value = row.value(key).or_else(|| match key {
            "pos" => row.value("from"),
            "from" => row.value("pos"),
            _ => None,
        });
        let mut entry = json!({"value":value,"spec":spec});
        // The scene compiler has already rejected missing and cyclic aliases.
        let mut resolved = value;
        while let Some(name) = resolved.and_then(|v| v.strip_prefix('$')) {
            resolved = shot
                .doc
                .rows
                .iter()
                .find(|r| r.id == name)
                .and_then(|r| r.value("value"));
        }
        if resolved != value {
            entry["resolved"] = json!(resolved);
        }
        return Ok(entry);
    }
    Ok(
        json!({"line":row.line,"id":id,"kind":row.sound.as_ref().unwrap_or(&row.kind),"args":row.args}),
    )
}

pub(super) fn run(shot: &Shot, audio: bool, ids: bool, id: Option<&str>) -> Result<Value> {
    let mut summary = shot.check()?;
    if let Some(id) = id {
        return show(shot, id);
    }
    summary["checked"] = json!(if audio { "scene+audio" } else { "scene" });
    if ids {
        let mut names = json!({});
        for row in &shot.doc.rows {
            names[&row.id] = match &row.sound {
                Some(kind) => json!(format!("sfx.{kind}")),
                None => json!(row.kind),
            };
        }
        summary["ids"] = names;
    }
    if audio {
        review::check_audio(&shot.scene, &mut summary)?;
    }
    Ok(summary)
}
