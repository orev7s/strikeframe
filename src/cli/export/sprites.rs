use super::super::{
    compact,
    output::{self, Staging, at},
};
use serde_json::{Value, json};
use std::{fs, path::Path};
use strikeframe::{
    render::View,
    scene::{Result, Scene},
};

pub(super) struct Atlas {
    width: u32,
    height: u32,
    columns: u32,
    pad: u32,
    rgba: Vec<u8>,
}

impl Atlas {
    pub(super) fn layout(
        (w, h): (u32, u32),
        n: u32,
        columns: Option<u32>,
        pad: u32,
    ) -> Result<Self> {
        let (cw, ch) = (w + 2 * pad, h + 2 * pad);
        let (max_cols, max_rows) = (8192 / cw, 8192 / ch);
        let min_cols = n.div_ceil(max_rows);
        let advice =
            "atlas exceeds 8192x8192. Reduce --size, --padding or -s scene.fps=, or use sequence";
        if min_cols > max_cols {
            return Err(advice.into());
        }
        let cols = columns.unwrap_or_else(|| {
            ((n as f64 * ch as f64 / cw as f64).sqrt().ceil() as u32)
                .clamp(min_cols, max_cols.min(n))
        });
        if cols < min_cols || cols > max_cols {
            return Err(format!(
                "{advice}. For these tiles use --columns {min_cols}..{max_cols}"
            ));
        }
        let width = cw * cols;
        let height = ch * n.div_ceil(cols);
        Ok(Self {
            width,
            height,
            columns: cols,
            pad,
            rgba: Vec::new(),
        })
    }

    fn add(&mut self, i: u32, (w, h): (u32, u32), rgba: &[u8], frame: &mut Value) {
        // Defer storage until assembly. Preflight and frame recovery only
        // need the layout, including for the largest 8192 square textures.
        if self.rgba.is_empty() {
            self.rgba.resize((self.width * self.height * 4) as usize, 0);
        }
        let p = self.pad;
        let x = (i % self.columns) * (w + 2 * p) + p;
        let y = (i / self.columns) * (h + 2 * p) + p;
        // Extruded edges stop bilinear filtering from sampling the next sprite.
        for row in y - p..y + h + p {
            let src = (row.clamp(y, y + h - 1) - y) * w * 4;
            let dst = (row * self.width + x) * 4;
            let pixels = &rgba[src as usize..(src + w * 4) as usize];
            self.rgba[dst as usize..(dst + w * 4) as usize].copy_from_slice(pixels);
            for k in 0..p {
                let l = (dst - (k + 1) * 4) as usize;
                let r = (dst + (w + k) * 4) as usize;
                self.rgba[l..l + 4].copy_from_slice(&pixels[..4]);
                self.rgba[r..r + 4].copy_from_slice(&pixels[pixels.len() - 4..]);
            }
        }
        let u = |px: u32| px as f64 / self.width as f64;
        let v = |px: u32| px as f64 / self.height as f64;
        frame["rect"] = json!([x, y, w, h]);
        frame["uv"] = json!([u(x), v(y), u(x + w), v(y + h)]);
    }
}

fn events(s: &Scene) -> Value {
    let mut events = Vec::new();
    let mut add = |id: &str, kind: &str, time: f32| {
        let frame = (time * s.fps as f32 + 0.0001).floor() as i32;
        events.push(json!({"id":id,"type":kind,"time_s":time,"frame":frame,
            "sample":(time*strike_sound::SAMPLE_RATE as f32).round() as i64}));
    };
    for (id, &t) in &s.marks {
        add(id, "mark", t)
    }
    for l in s.layers.iter().filter(|l| l.visible) {
        add(&l.id, "visual", l.start)
    }
    for c in &s.sounds {
        add(&c.id, "sound", c.start)
    }
    events.sort_by(|a, b| {
        a["time_s"]
            .as_f64()
            .unwrap()
            .total_cmp(&b["time_s"].as_f64().unwrap())
    });
    Value::Array(events)
}

pub(super) fn write(
    source: &mut impl super::Frames,
    s: &Scene,
    view: View,
    out: &Path,
    mut atlas: Option<Atlas>,
    wav: bool,
) -> Result<Option<Value>> {
    let n = s.frame_count();
    let (w, h) = view.size;
    output::empty_dir(out)?;
    let stage = Staging::new(out)?;
    let mut meta = json!({"version":1,"name":s.name,"fps":s.fps,"duration_s":s.duration,
        "size":[w,h],"frame_count":n,"origin":"top-left","alpha":if view.bg.has_alpha(){"straight"}else{"opaque"},
        "sample_rate":strike_sound::SAMPLE_RATE,"events":events(s)});
    let mut report =
        json!({"out":out,"frames":n,"size":[w,h],"manifest":out.join("manifest.json")});
    if wav {
        let mix = strike_sound::mix(&s.sounds, s.duration, &s.base)?;
        strike_media::wav(&stage.path().join("mix.wav"), &mix.samples)?;
        meta["audio"] = json!("mix.wav");
        super::mix_levels(&mut report, &mix.report);
    }
    let mut frames = Vec::with_capacity(n as usize);
    for i in 0..n {
        if source.stopped()? {
            return Ok(None);
        }
        let start = i as f64 / s.fps as f64;
        let end = ((i + 1) as f64 / s.fps as f64).min(s.duration as f64);
        let mut frame = json!({"index":i,"time_s":start,"duration_s":end-start});
        if let Some(atlas) = atlas.as_mut() {
            atlas.add(i, view.size, &source.rgba(s, view, i)?, &mut frame);
        } else {
            let name = format!("{i:05}.png");
            source.png(s, view, i, &stage.path().join(&name))?;
            frame["file"] = json!(name);
        }
        frames.push(frame);
    }
    if let Some(a) = atlas {
        strike_media::png(&stage.path().join("atlas.png"), a.width, a.height, &a.rgba)?;
        meta["atlas"] = json!({"file":"atlas.png","size":[a.width,a.height],"columns":a.columns,"padding":a.pad,"uv":"u0,v0,u1,v1","rect":"x,y,width,height"});
        report["atlas"] = json!(out.join("atlas.png"));
        report["texture_size"] = json!([a.width, a.height]);
    }
    if wav {
        report["audio"] = json!(out.join("mix.wav"))
    }
    meta["frames"] = Value::Array(frames);
    compact(&mut meta);
    let manifest = stage.path().join("manifest.json");
    fs::write(
        &manifest,
        serde_json::to_vec(&meta).map_err(|e| e.to_string())?,
    )
    .map_err(|e| at(&manifest, e))?;
    stage.publish(out)?;
    Ok(Some(report))
}

#[test]
fn padding_extrudes_pixels_without_bleed() {
    let mut a = Atlas::layout((2, 2), 2, Some(2), 1).unwrap();
    let mut f = json!({});
    a.add(0, (2, 2), &[42; 16], &mut f);
    a.add(1, (2, 2), &[108; 16], &mut f);
    assert_eq!(f["rect"], json!([5, 1, 2, 2]));
    assert_eq!(f["uv"], json!([0.625, 0.25, 0.875, 0.75]));
    for row in a.rgba.as_chunks::<32>().0 {
        assert_eq!(&row[..16], &[42; 16]);
        assert_eq!(&row[16..], &[108; 16]);
    }
    assert!(Atlas::layout((4096, 4096), 5, None, 1).is_err());
}
