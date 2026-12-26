//! Keep validation cheap. Compile once and only mix when requested.
use super::shot::Shot;
use crate::review;
use serde_json::{Value, json};
use strikeframe::scene::Result;

pub(super) fn show(shot: &Shot, id: &str) -> Result<Value> {
    let row = shot.doc.rows.iter().find(|r| r.id == id)
        .ok_or_else(|| format!("unknown id '{id}'"))?;
    Ok(json!({"line":row.line,"id":id,"kind":row.sound.as_ref().unwrap_or(&row.kind),"args":row.args}))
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
