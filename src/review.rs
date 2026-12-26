//! Seek-based shot review. These entry points return only a small file index.
//! Detailed per-frame measurements live alongside the rendered media.
mod edits;
mod measure;
mod picture;
mod sampling;
mod sound;

pub use sampling::times;
use measure::{Delta, GUIDE};
use picture::{GOLD, MINT, MUTED, Sheet};
use serde_json::{Value, json};
use std::{fs, path::Path};
use strike_sound::SAMPLE_RATE;
use strikeframe::{
    render::{Engine, View},
    scene::{Backdrop, Result, Scene},
};

fn view_info(v: View) -> Value {
    json!({"size":v.size,"backdrop":format!("{:?}",v.bg),"reverse":v.reverse,
           "samples":v.samples,"shutter":v.shutter})
}

fn report(dir: &Path, data: &Value) -> Result<()> {
    let path = dir.join("report.json");
    fs::write(
        &path,
        serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("{}: {e}", path.display()))
}

fn ms(t: f32) -> Value {
    let value = number(t * 1000.);
    if value.fract() == 0. {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn number(x: f32) -> f64 {
    (x as f64 * 1000.).round() / 1000.
}

// Share the real mix diagnostics between inspect and the file-free audio check.
// A nominal cue duration cannot predict a sample trim or a reverb tail.
fn audio_flags(scene: &Scene, r: &strike_sound::MixReport, out: &mut Value, flags: &mut Vec<&'static str>) {
    let trimmed: Vec<_> = r.cues.iter().filter(|c| c.truncated).map(|c| &c.id).collect();
    if !trimmed.is_empty() {
        flags.push("audio_tail_trimmed");
        out["truncated"] = json!(trimmed);
        out["hint"] = json!("Lengthen scene.dur or shorten the named cues or decay. Recheck with --audio.");
    }
    if r.limited_frames > 0 {
        flags.push("limited");
    }
    if r.clipped_frames > 0 {
        flags.push("clipped");
    }
    if !scene.sounds.is_empty() && r.peak == 0. {
        flags.push("silent_mix");
    }
}

pub fn check_audio(scene: &Scene, summary: &mut Value) -> Result<()> {
    let r = sound::mix(scene)?.report;
    let mut flags = vec![];
    audio_flags(scene, &r, summary, &mut flags);
    summary["audio"] = json!({"peak_db":number(r.peak_db),"rms_db":number(r.rms_db),
        "limited_frames":r.limited_frames,"clipped_frames":r.clipped_frames});
    if let Some(warnings) = summary["warnings"].as_array_mut() {
        warnings.extend(flags.into_iter().map(Value::from));
    }
    Ok(())
}

pub fn inspect(
    engine: &mut Engine,
    scene: &Scene,
    view: View,
    dir: &Path,
    times: &[f32],
) -> Result<Value> {
    view.validate()?;
    let sound_only = scene.plate.is_none()
        && scene.layers.is_empty()
        && !scene.sounds.is_empty()
        && times.is_empty();
    let times = sampling::select(&[scene], times, &[])?;
    let (w, h) = view.size;
    let mut strip = Sheet::new(view.size, times.len(), false);
    let mut frames = vec![];
    let mut flags = vec![];
    let mut peak = None;
    let mut best = 0;
    let mut crop = false;
    let mut clipped = 0_f32;
    let visual_times = if sound_only { &[][..] } else { &times };
    for (i, &t) in visual_times.iter().enumerate() {
        let rgba = engine.frame(scene, t, view)?;
        stamp(&mut strip, scene, &rgba, i, t);
        let delta = Delta::between(engine.neutral(view)?, &rgba, w as usize, None);
        let active: Vec<_> = scene
            .layers
            .iter()
            .filter(|l| l.visible && l.force > 0. && l.start <= t && t < l.end())
            .map(|l| &l.id)
            .collect();
        let mut frame = json!({"time_s":t,"audio_frame":(t*SAMPLE_RATE as f32).round() as usize,
                             "active":active,"vs_neutral":delta});
        if view.bg.is_stage() {
            frame["target_covered_pct"] = json!(engine.metrics(&rgba)?.target_covered_pct);
        }
        frames.push(frame);
        crop |= !delta.edges.is_empty();
        clipped = clipped.max(delta.clipped_pct);
        if delta.energy > best {
            best = delta.energy;
            peak = Some((i, t, rgba, delta));
        }
    }
    if crop {
        flags.push("touches_edge");
    }
    if clipped > 1. {
        flags.push("highlights_over_1pct");
    }
    if !scene.warnings.is_empty() {
        flags.push("scene_warnings");
    }

    let mut index = json!({"report":dir.join("report.json")});
    if !scene.warnings.is_empty() {
        index["warnings"] = json!(scene.warnings);
    }
    let mut data = json!({"scene":scene.summary(),"view":view_info(view),"frames":frames,"metrics":GUIDE,
        "peak_method":"Highest sampled squared contrast weighted by output brightness. F is an exact frame seek, ~F the nearest exported frame. Times on the sheet are rounded to microseconds."});
    if !scene.sounds.is_empty() {
        let mix = sound::mix(scene)?;
        audio_flags(scene, &mix.report, &mut index, &mut flags);
        strike_media::wav(&dir.join("mix.wav"), &mix.samples)?;
        sound::chart(&dir.join("sound.png"), &mix, scene, &times)?;
        index["mix"] = json!(dir.join("mix.wav"));
        index["sound"] = json!(dir.join("sound.png"));
        data["audio"] = json!({"sample_rate":SAMPLE_RATE,"mix":mix.report,
            "ticks_s":times,"chart":"Waveforms show signed peak envelopes and RMS. Teal ticks are sampled times. Gold is the hit mark. Spectrum shows stereo power in centered Hann windows on a log frequency axis in Hz."});
        if let Some((_, t, _, _)) = &peak
            && let Some(audio) = mix.report.peak_time
        {
            data["audio"]["peak_minus_sampled_visual_ms"] = json!(number((audio - t) * 1000.));
        }
    }
    if let Some((i, t, rgba, delta)) = peak {
        let tag = if sampling::hit(scene, t) {
            "HIT + SAMPLE MAX"
        } else {
            "SAMPLE MAX"
        };
        strip.label(i, t, "", tag, GOLD);
        let (detail, rect) = delta.detail(&rgba, view.size);
        strike_media::png(&dir.join("peak.png"), w, h, &rgba)?;
        detail.save(&dir.join("detail.png"))?;
        data["detail_bounds"] = json!(rect);
        data["sample_peak_s"] = json!(t);
        index["peak"] = json!(dir.join("peak.png"));
        index["detail"] = json!(dir.join("detail.png"));
        index["sample_peak_ms"] = ms(t);
        if view.bg.is_stage() {
            let other = View {
                reverse: !view.reverse,
                ..view
            };
            let rgba = engine.frame(scene, t, other)?;
            strike_media::png(&dir.join("reverse.png"), w, h, &rgba)?;
            index["reverse"] = json!(dir.join("reverse.png"));
            data["opposite_camera"] = json!(engine.metrics(&rgba)?);
        }
    } else if scene.layers.iter().any(|l| l.visible) {
        flags.push("no_visible_samples");
    }
    if !sound_only {
        if view.bg.has_alpha() {
            strip.matte();
            data["preview_matte_rgb"] = json!(picture::INK[..3]);
        }
        strip.image.save(&dir.join("sheet.png"))?;
        index["sheet"] = json!(dir.join("sheet.png"));
    }
    data["flags"] = json!(flags);
    if !flags.is_empty() {
        index["flags"] = json!(flags);
    }
    report(dir, &data)?;
    Ok(index)
}

/// Stream a pair of native renders at every export time. Memory stays bounded
/// independently of the frame count (at most 60 seconds at 240 fps).
pub fn compare_all(
    engine: &mut Engine,
    a: &Scene,
    b: &Scene,
    view: View,
    dir: Option<&Path>,
) -> Result<Value> {
    view.validate()?;
    if a.fps != b.fps || a.duration != b.duration {
        return Err(format!(
            "--all-frames needs matching fps and duration ({} fps, {}s vs {} fps, {}s). Use sampled compare -o DIR for different timelines",
            a.fps, a.duration, b.fps, b.duration
        ));
    }
    let frames = a.frame_count();
    let mut first = None;
    let mut last = None;
    let mut changed = 0;
    let mut rgba_equal = true;
    for frame in 0..frames {
        let t = frame as f32 / a.fps as f32;
        let x = engine.frame(a, t, view)?;
        let y = engine.frame(b, t, view)?;
        if x != y {
            rgba_equal = false;
            // Keep the same visible-difference rule as sampled compare, even
            // when raw straight RGB differs behind zero or very low alpha.
            if Delta::between(&x, &y, view.size.0 as usize, None).nonzero_pixels > 0 {
                first.get_or_insert(frame);
                last = Some(frame);
                changed += 1;
            }
        }
    }
    let audio_changed = if a.sounds.is_empty() && b.sounds.is_empty() {
        json!(false)
    } else {
        sound::compare(&sound::mix(a)?, &sound::mix(b)?)["changed"].clone()
    };
    let mut summary = json!({"all_frames":true,"frames":frames,"fps":a.fps,"size":view.size,
        "changed_frames":changed,"rgba_equal":rgba_equal,"audio_changed":audio_changed});
    if first.is_some() {
        summary["first_changed_frame"] = json!(first);
        summary["last_changed_frame"] = json!(last);
    }
    if let Some(dir) = dir {
        let mut data = summary.clone();
        data["view"] = view_info(view);
        data["duration_s"] = json!(a.duration);
        data["comparison"] = json!("Zero-based export frames. rgba_equal compares straight RGBA bytes. changed_frames counts any premultiplied sRGB or alpha byte difference. Audio compares the complete stereo PCM24 mix.");
        report(dir, &data)?;
        summary["report"] = json!(dir.join("report.json"));
    }
    Ok(summary)
}

pub fn compare(
    engine: &mut Engine,
    a: &Scene,
    b: &Scene,
    view: View,
    dir: &Path,
    times: &[f32],
) -> Result<Value> {
    view.validate()?;
    let edits = edits::between(a, b);
    if view.bg != Backdrop::Clear && a.plate.is_some() != b.plate.is_some() {
        return Err("match the plate backgrounds or compare --transparent".into());
    }
    let times = sampling::select(&[a, b], times, &edits.focus)?;
    let has_audio = !a.sounds.is_empty() || !b.sounds.is_empty();
    let sound_only = has_audio
        && a.plate.is_none()
        && b.plate.is_none()
        && a.layers.is_empty()
        && b.layers.is_empty();
    let visual_times = if sound_only { &[][..] } else { &times };
    let tile_size = if sound_only { (1, 1) } else { view.size };
    let mut pairs = Sheet::new(tile_size, visual_times.len().max(1), true);
    let mut changes = Sheet::new(tile_size, visual_times.len().max(1), false);
    let mut frames = vec![];
    let mut changed = 0;
    let mut max_pct = 0_f32;
    let mut region = None;
    let mut hottest = None;
    let mut energy = 0.;
    let (w, h) = tile_size;
    let mut map = picture::Image::new(w as usize, h as usize, [0, 0, 0, 255]);
    for (i, &t) in visual_times.iter().enumerate() {
        let mut capture = |s: &Scene, slot: usize, side: &str, color| {
            let past_end = t > s.duration;
            let pixels = if past_end {
                engine.neutral_at(s, s.duration, view)?.to_vec()
            } else {
                engine.frame(s, t, view)?
            };
            pairs.frame(slot, &pixels);
            let tag = if past_end {
                "ENDED"
            } else if sampling::hit(s, t) {
                "HIT"
            } else {
                ""
            };
            pairs.label(slot, t, side, tag, color);
            Ok::<_, String>(pixels)
        };
        let before = capture(a, 2 * i, "A  ", MUTED)?;
        let after = capture(b, 2 * i + 1, "B  ", MINT)?;
        for pixel in map.pixels.as_chunks_mut::<4>().0 {
            *pixel = [0, 0, 0, 255];
        }
        let diff = Delta::between(&before, &after, w as usize, Some(&mut map.pixels));
        if let Some([x, y, r, d]) = diff.bounds {
            let [left, top, right, bottom] = region.unwrap_or([x, y, r, d]);
            region = Some([left.min(x), top.min(y), right.max(r), bottom.max(d)]);
        }
        if diff.nonzero_pixels != 0 {
            changed += 1;
            max_pct = max_pct.max(diff.changed_pct);
            if diff.mean_delta > energy || hottest.is_none() {
                energy = diff.mean_delta;
                hottest = Some(t);
            }
        }
        changes.frame(i, &map.pixels);
        changes.label(
            i,
            t,
            "",
            &format!("{:.2}%", diff.changed_pct),
            if diff.changed_pixels > 0 { GOLD } else { MUTED },
        );
        frames.push(json!({"time_s":t,"a_ended":t>a.duration,"b_ended":t>b.duration,"delta":diff}));
    }
    let mut summary = json!({
        "report":dir.join("report.json"),"sheet":dir.join("compare.png"),
        "changed_frames":changed,"samples":visual_times.len()
    });
    if let Some(t) = hottest {
        summary["strongest_ms"] = ms(t);
        summary["changes"] = json!(dir.join("changes.png"));
        summary["max_changed_pct"] = json!(number(max_pct));
    }
    if let Some(bounds) = region {
        summary["bounds"] = json!(bounds);
    }
    for (key, field) in [
        ("hit.at", "hit_shift_ms"),
        ("scene.dur", "duration_delta_ms"),
    ] {
        if let Some(v) = edits.timing_ms.get(key) {
            summary[field] = json!(v);
        }
    }
    if !edits.fields.is_empty() {
        let mut brief = Vec::new();
        let mut fields: Vec<_> = edits.fields.iter().collect();
        fields.sort_by_key(|(id, keys)| {
            keys.len() == 1 && keys[0] == "at" && !a.marks.contains_key(*id)
        });
        for (id, keys) in fields.into_iter().take(3) {
            brief.push(if keys.len() <= 3 {
                format!("{id}.{}", keys.join("/"))
            } else {
                format!("{id} ({} fields)", keys.len())
            });
        }
        if edits.fields.len() > 3 {
            brief.push(format!("+{} more", edits.fields.len() - 3));
        }
        summary["edits"] = json!(brief);
    }
    let mut data = json!({
        "before":a.summary(),"after":b.summary(),"view":view_info(view),
        "changed_fields":edits.fields,"timing_delta_ms":edits.timing_ms,
        "metrics":GUIDE,"frames":frames,"bounds":region,
        "comparison":"A is before, B is after. Both use the same view. Beyond a shorter shot: neutral plate and silence. Changes are shown on black using a fixed square-root intensity scale. Frame counts refer to samples with nonzero delta.",
    });
    if has_audio {
        let (x, y) = (sound::mix(a)?, sound::mix(b)?);
        if sound_only {
            sound::pair(&dir.join("compare.png"), &x, &y, &times)?;
            data["ticks_s"] = json!(times);
        }
        let audio = sound::compare(&x, &y);
        summary["audio_changed"] = audio["changed"].clone();
        if audio["changed"] == true {
            strike_media::wav(&dir.join("before.wav"), &x.samples)?;
            strike_media::wav(&dir.join("after.wav"), &y.samples)?;
            summary["before"] = json!(dir.join("before.wav"));
            summary["after"] = json!(dir.join("after.wav"));
            if !audio["rms_db_delta"].is_null() {
                summary["rms_db_delta"] = audio["rms_db_delta"].clone();
            }
        }
        data["audio"] = audio;
    }
    if !sound_only {
        if view.bg.has_alpha() {
            pairs.matte();
            data["preview_matte_rgb"] = json!(picture::INK[..3]);
        }
        pairs.image.save(&dir.join("compare.png"))?;
    }
    if changed > 0 {
        changes.image.save(&dir.join("changes.png"))?;
    }
    report(dir, &data)?;
    Ok(summary)
}

pub fn sheet(
    engine: &mut Engine,
    scene: &Scene,
    view: View,
    path: &Path,
    times: &[f32],
) -> Result<Value> {
    view.validate()?;
    let times = sampling::select(&[scene], times, &[])?;
    let mut strip = Sheet::new(view.size, times.len(), false);
    for (i, &t) in times.iter().enumerate() {
        let rgba = engine.frame(scene, t, view)?;
        stamp(&mut strip, scene, &rgba, i, t);
    }
    strip.image.save(path)?;
    Ok(json!({"sheet":path,"times_ms":times.iter().copied().map(ms).collect::<Vec<_>>()}))
}

fn stamp(strip: &mut Sheet, scene: &Scene, rgba: &[u8], i: usize, t: f32) {
    strip.frame(i, rgba);
    if sampling::hit(scene, t) {
        strip.label(i, t, "", "HIT", GOLD);
    } else if t == scene.duration {
        strip.label(i, t, "", "END", MUTED);
    } else {
        let frame = ((t * scene.fps as f32).round() as u32).min(scene.frame_count() - 1);
        let prefix = if t == frame as f32 / scene.fps as f32 {
            ""
        } else {
            "~"
        };
        strip.label(i, t, "", &format!("{prefix}F{frame:03}"), MUTED);
    }
}

#[cfg(test)]
mod tests;
