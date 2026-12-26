use super::{Result, Row};
use glam::Vec3;
use std::collections::{BTreeMap, HashMap};

pub fn number(s: &str) -> Result<f32> {
    s.parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("expected a finite number, got '{s}'"))
}
pub fn bounded(name: &str, s: &str, min: f32, max: f32) -> Result<f32> {
    let v = number(s)?;
    if !(min..=max).contains(&v) {
        Err(format!("{name} must be in {min}..{max}, got {s}"))
    } else {
        Ok(v)
    }
}
pub fn uint(name: &str, s: &str, min: u32, max: u32) -> Result<u32> {
    s.parse()
        .ok()
        .filter(|v| (min..=max).contains(v))
        .ok_or_else(|| format!("{name} must be an integer in {min}..{max}"))
}
pub fn boolean(s: &str) -> Result<bool> {
    match s {
        "true" | "on" | "1" => Ok(true),
        "false" | "off" | "0" => Ok(false),
        _ => Err(format!("expected true or false, got '{s}'")),
    }
}
pub fn size(s: &str) -> Result<(u32, u32)> {
    let (a, b) = s.split_once('x').ok_or("expected size WIDTHxHEIGHT")?;
    let (w, h) = (uint("width", a, 16, 4096)?, uint("height", b, 16, 4096)?);
    if w * h > 9_000_000 {
        return Err("frame size exceeds 9 megapixels".into());
    }
    Ok((w, h))
}
pub fn srgb_in(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
pub fn color(s: &str) -> Result<Vec3> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    if !(hex.len() == 3 || hex.len() == 6) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("expected RGB hex like #ff4738, got '{s}'"));
    }
    let len = hex.len() / 3;
    let component = |i| {
        srgb_in(
            u8::from_str_radix(&hex[i * len..i * len + len], 16).unwrap() as f32
                / if len == 1 { 15. } else { 255. },
        )
    };
    Ok(Vec3::new(component(0), component(1), component(2)))
}
pub fn point(s: &str, defs: &HashMap<String, Vec3>) -> Result<Vec3> {
    if let Some(v) = defs.get(s) {
        return Ok(*v);
    }
    let mut it = s.split(',');
    match (it.next(), it.next(), it.next(), it.next()) {
        (Some(x), Some(y), Some(z), None) => Ok(Vec3::new(
            bounded("x", x, -128., 128.)?,
            bounded("y", y, -128., 128.)?,
            bounded("z", z, -128., 128.)?,
        )),
        _ => Err(format!(
            "unknown point '{s}' (actor, target, center, floor or x,y,z)"
        )),
    }
}

pub fn seconds(s: &str, fps: u32) -> Result<f32> {
    let v = if let Some(t) = s.strip_suffix("ms") {
        number(t)? / 1000.
    } else if let Some(t) = s.strip_suffix('f') {
        if fps == 0 {
            return Err("frame times require positive fps".into());
        }
        number(t)? / fps as f32
    } else {
        number(s.strip_suffix('s').unwrap_or(s))?
    };
    if v.abs() > 3600. {
        return Err("time out of range".into());
    }
    Ok(v)
}

fn split_time(s: &str, fps: u32) -> Result<(&str, f32)> {
    if s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        let i = s.find(['+', '-']).unwrap_or(s.len());
        let offset = if i < s.len() {
            seconds(&s[i..], fps)?
        } else {
            0.
        };
        Ok((&s[..i], offset))
    } else {
        Ok(("", seconds(s, fps)?))
    }
}

// Cancellation in e.g. hit-2f can put an onset one ULP beyond the
// requested frame. Only snap sums within the operands' rounding error.
pub(super) fn add_offset(base: f32, delta: f32, fps: u32) -> f32 {
    if delta == 0. {
        return base;
    }
    let t = base + delta;
    let nearest = (t * fps as f32).round() / fps as f32;
    if (nearest - t).abs() <= f32::EPSILON * (base.abs() + delta.abs()) {
        nearest
    } else {
        t
    }
}

pub fn moment(s: &str, fps: u32, marks: &BTreeMap<String, f32>, duration: f32) -> Result<f32> {
    let (name, offset) = split_time(s, fps)?;
    if name.is_empty() {
        return Ok(offset);
    }
    let time = if name == "end" {
        duration
    } else {
        *marks
            .get(name)
            .ok_or_else(|| format!("unknown timing mark '{name}'"))?
    };
    Ok(add_offset(time, offset, fps))
}

pub fn resolve(rows: &[Row], fps: u32, duration: f32) -> Result<BTreeMap<String, f32>> {
    let mut marks = BTreeMap::new();
    let mut pending = Vec::new();
    for row in rows.iter().filter(|r| r.kind == "mark") {
        if row.id == "end" {
            return Err(format!("line {}: 'end' is the scene duration", row.line));
        }
        let expr = row.value("at").ok_or("mark needs a time")?;
        let (name, delta) = split_time(expr, fps).map_err(|e| format!("line {}: {e}", row.line))?;
        pending.push((row, name, delta));
    }
    while !pending.is_empty() {
        let was = pending.len();
        pending.retain(|&(row, name, delta)| {
            let value = match name {
                "" => delta,
                "end" => add_offset(duration, delta, fps),
                _ => match marks.get(name) {
                    Some(&base) => add_offset(base, delta, fps),
                    None => return true,
                },
            };
            marks.insert(row.id.clone(), value);
            false
        });
        if was == pending.len() {
            let (row, name, _) = pending
                .iter()
                .find(|(_, name, _)| !pending.iter().any(|(r, _, _)| r.id == *name))
                .copied()
                .unwrap_or(pending[0]);
            return Err(format!(
                "line {}: missing mark or circular timing reference '{}' in '{}'",
                row.line, name, row.id
            ));
        }
    }
    Ok(marks)
}

#[derive(Clone, Debug)]
pub struct Track {
    keys: Vec<(f32, f32)>,
    smooth: bool,
}
impl From<Track> for strike_sound::Curve {
    fn from(track: Track) -> Self {
        Self {
            keys: track.keys,
            smooth: track.smooth,
        }
    }
}
impl Track {
    pub fn from(row: &Row, key: &str, default: f32, lo: f32, hi: f32) -> Result<Self> {
        let v = match row.value(key) {
            Some(s) => s,
            None => {
                return Ok(Self {
                    keys: vec![(0., default)],
                    smooth: false,
                });
            }
        };
        let smooth = v.starts_with('~');
        let s = v.strip_prefix('~').unwrap_or(v);
        let mut keys = vec![];
        let parts: Vec<_> = s.split(',').take(129).collect();
        if parts.len() > 128 {
            return Err("a curve may have up to 128 keys".into());
        }
        for (i, raw) in parts.iter().enumerate() {
            let (t, val) = if let Some((t, v)) = raw.split_once(':') {
                (bounded("key time", t, 0., 1.)?, v)
            } else {
                (i as f32 / (parts.len() - 1).max(1) as f32, *raw)
            };
            if keys.last().is_some_and(|&(prev, _)| t <= prev) {
                return Err(format!("keys for {key} must use increasing times"));
            }
            keys.push((t, bounded(key, val, lo, hi)?));
        }
        Ok(Self { keys, smooth })
    }
    #[inline]
    pub fn at(&self, t: f32) -> f32 {
        if self.keys.len() == 1 || !t.is_finite() || t <= self.keys[0].0 {
            return self.keys[0].1;
        }
        let n = self.keys.partition_point(|k| k.0 < t);
        if n == self.keys.len() {
            return self.keys[n - 1].1;
        }
        let (ta, va) = self.keys[n - 1];
        let (tb, vb) = self.keys[n];
        let mut u = (t - ta) / (tb - ta);
        if self.smooth {
            u = u * u * (3. - 2. * u)
        }
        va + (vb - va) * u
    }
}

impl Row {
    pub fn arg<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.value(key).unwrap_or(default)
    }
    pub fn val(&self, key: &str, default: f32, lo: f32, hi: f32) -> Result<f32> {
        match self.value(key) {
            Some(v) => bounded(key, v, lo, hi),
            None => Ok(default),
        }
    }
    pub fn seed(&self, root: u64) -> Result<u64> {
        match self.value("seed") {
            Some(s) => s
                .parse()
                .map_err(|_| "seed must be an unsigned 64-bit integer".into()),
            None => Ok(self
                .id
                .bytes()
                .fold(root, |h, b| h.wrapping_mul(16777619) ^ (b as u64))),
        }
    }
    pub fn keys(&self, allowed: &[&str]) -> Result<()> {
        if let Some(k) = self.args.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(format!(
                "unknown option '{k}' for {}. See fx spec {}",
                self.kind, self.kind
            ));
        }
        Ok(())
    }
}
