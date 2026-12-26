//! Pick a small set of interesting instants without decoding a whole movie.
//! Sub-frame seeks matter for flashes shorter than one output frame.
use strikeframe::scene::{Kind, Result, Scene};

const LIMIT: usize = 64;
const TOO_MANY: &str = "specify at most 64 review times per command. Split ranges (e.g. -a 0f..63f). Only compare and layers support --all-frames";

/// Resolve frame ranges on the first shot's clock. The second shot may be longer.
pub fn times(scene: &Scene, marks: &[String], duration: f32) -> Result<Vec<f32>> {
    let mut result = Vec::new();
    for mark in marks {
        let mut push = |t: f32| {
            if !(0.0..=duration).contains(&t) {
                return Err(format!("--at {mark} is outside 0..{duration}s"));
            }
            if result.len() == LIMIT {
                return Err(TOO_MANY.to_owned());
            }
            result.push(t);
            Ok(())
        };
        if let Some((a, b)) = mark.split_once("..") {
            let frame = |s: &str| s.strip_suffix('f')?.parse::<u32>().ok();
            let (Some(start), Some(end)) = (frame(a), frame(b)) else {
                return Err(format!(
                    "--at {mark}: use an inclusive frame range like 28f..32f"
                ));
            };
            if end < start {
                return Err(format!("--at {mark}: put the earlier frame first"));
            }
            for i in start..=end {
                push(i as f32 / scene.fps as f32)?;
            }
        } else {
            push(scene.time(mark).map_err(|e| format!("--at {mark}: {e}"))?)?;
        }
    }
    Ok(result)
}

pub fn select(scenes: &[&Scene], explicit: &[f32], edits: &[f32]) -> Result<Vec<f32>> {
    let duration = scenes.iter().map(|s| s.duration).fold(0., f32::max);
    if !explicit.is_empty() {
        if explicit.len() > LIMIT {
            return Err(TOO_MANY.into());
        }
        if let Some(t) = explicit.iter().find(|&&t| !(0.0..=duration).contains(&t)) {
            return Err(format!("review time {t}s is outside 0..={duration}s"));
        }
        return Ok(explicit.to_vec());
    }

    let mut peaks = Vec::new();
    let mut hits = Vec::new();
    let mut first = duration;
    let mut last = 0_f32;
    for scene in scenes {
        let mut contact = None;
        for l in scene.layers.iter().filter(|l| l.visible && l.force > 0.) {
            let end = l.end().min(scene.duration);
            first = first.min(l.start);
            last = last.max(end);
            let peak = if l.kind == Kind::Flash {
                l.start + 0.3 * (end - l.start)
            } else if l.peak() >= end {
                l.start + 0.6 * (end - l.start)
            } else {
                l.peak()
            };
            let rank = match l.kind {
                Kind::Flash => 3,
                Kind::Slash | Kind::Bolt | Kind::Beam => 2,
                _ => 1,
            };
            peaks.push((rank, peak));
            if contact.is_none_or(|(r, _)| rank > r) {
                contact = Some((rank, if rank == 3 { l.start } else { peak }));
            }
        }
        if let Some(t) = scene
            .marks
            .get("hit")
            .copied()
            .filter(|&t| (0.0..scene.duration).contains(&t))
            .or_else(|| contact.map(|(_, t)| t))
        {
            hits.push(t);
        }
    }
    if peaks.is_empty() {
        for s in scenes {
            for c in &s.sounds {
                first = first.min(c.start);
                last = last.max((c.start + c.duration / c.speed).min(s.duration));
                peaks.push((1, c.start));
            }
        }
    }
    if last <= first {
        first = 0.;
        last = duration;
    }
    peaks.sort_by_key(|&(r, _)| std::cmp::Reverse(r));
    let span = last - first;
    let hit = hits
        .first()
        .copied()
        .or_else(|| peaks.first().map(|&(_, t)| t))
        .unwrap_or(first + span * 0.4);
    let frame = 1. / scenes.iter().map(|s| s.fps).max().unwrap() as f32;
    let recovery = if last < duration {
        (last + frame).min(duration)
    } else {
        last - (span * 0.04).min(frame)
    };
    let approach = if hit > first {
        first + (hit - first) * 0.68
    } else {
        (first - frame).max(0.)
    };
    let mut out = Vec::with_capacity(6);
    let mut take = |t: f32, gap: f32| {
        if out.len() < 6
            && (0.0..=duration).contains(&t)
            && out.iter().all(|u: &f32| (t - u).abs() > gap)
        {
            out.push(t);
        }
    };
    for t in hits {
        take(t, 0.00001);
    }
    // A short second version must not conceal a newly added or trimmed tail.
    let shorter = scenes.iter().map(|s| s.duration).fold(duration, f32::min);
    if shorter < last {
        take(shorter + (last - shorter) * 0.4, 0.00001);
    }
    for &t in edits.iter().take(2) {
        take(t, 0.00001);
    }
    take(approach, span * 0.012);
    take(recovery, 0.00001);
    if let Some(&(_, peak)) = peaks.first() {
        take(peak, 0.00001);
    }
    // Seek through fast follow-through, then leave room for the longer tail.
    take(hit + (last - hit) * 0.14, span * 0.045);
    take(hit + (last - hit) * 0.53, span * 0.09);
    for (_, peak) in peaks {
        take(peak, span * 0.06);
    }
    for i in [1, 3, 5, 7, 2, 4, 6, 0] {
        take(first + span * i as f32 / 8., span * 0.045);
    }
    // Very short or empty scenes still receive six distinct samples.
    for i in 0..=8 {
        take(duration * i as f32 / 8., 0.00001);
    }
    out.sort_by(f32::total_cmp);
    Ok(out)
}

pub fn hit(scene: &Scene, t: f32) -> bool {
    scene.marks.get("hit") == Some(&t)
}
