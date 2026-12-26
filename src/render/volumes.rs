use super::*;
use rayon::prelude::*;
use std::{
    fs::{self, File},
    io::BufReader,
    time::SystemTime,
};
use strike_flow::{Config, Mode};

const MAX_IMAGE_PIXELS: usize = 16_777_216;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct FlowKey {
    kind: Kind,
    seed: u64,
    resolution: usize,
    duration: f32,
    wind: f32,
    turbulence: f32,
}

impl FlowKey {
    fn for_layer(l: &Layer) -> Result<Self> {
        if !(32..=256).contains(&l.grid) {
            return Err("fluid grid must be 32..256".into());
        }
        Ok(Self {
            kind: l.kind,
            seed: l.seed,
            resolution: l.grid,
            duration: l.duration,
            wind: l.wind,
            turbulence: l.turbulence,
        })
    }

    fn build(self) -> Flow {
        Flow::new(Config {
            mode: match self.kind {
                Kind::Fire => Mode::Fire,
                Kind::Smoke => Mode::Smoke,
                _ => Mode::Ink,
            },
            resolution: self.resolution,
            seed: self.seed,
            duration: self.duration,
            wind: self.wind,
            turbulence: self.turbulence,
        })
    }
}

fn reserve_cells(res: &mut Resources, needed: usize) {
    let held: usize = res
        .flows
        .values()
        .map(|(k, _)| k.resolution * k.resolution)
        .sum();
    if held + needed > crate::scene::MAX_FLOW_CELLS {
        res.flows.clear();
    }
}

/// Advance independent grids in the current pool. Rasterization stays in
/// authored order. Masked layers may be skipped, so leave them demand-driven.
pub(super) fn prepare_flows(scene: &Scene, time: f32, res: &mut Resources) -> Result<()> {
    let mut active = Vec::new();
    let mut cells = 0;
    for l in &scene.layers {
        if matches!(l.kind, Kind::Smoke | Kind::Fire | Kind::Ink)
            && l.visible
            && l.force > 0.
            && l.mask.is_none()
            && time >= l.start
            && time < l.end()
            && Brush::evaluate(l, time).opacity() > 0.
        {
            active.push((l, FlowKey::for_layer(l)?));
            cells += l.grid * l.grid;
        }
    }
    if active.len() < 2 || rayon::current_num_threads() == 1 {
        return Ok(());
    }
    if cells > crate::scene::MAX_FLOW_CELLS {
        return Err("too many simultaneous fluid cells".into());
    }
    let pending: Vec<_> = active
        .into_iter()
        .map(|(l, key)| {
            let (id, flow) = match res.flows.remove_entry(&l.id) {
                Some((id, (prev, flow))) if prev == key => (id, Some(flow)),
                _ => (l.id.clone(), None),
            };
            (id, key, flow, time - l.start)
        })
        .collect();
    reserve_cells(res, cells);
    res.flows
        .par_extend(pending.into_par_iter().map(|(id, key, saved, seconds)| {
            let mut flow = saved.unwrap_or_else(|| key.build());
            flow.seek(seconds);
            (id, (key, flow))
        }));
    Ok(())
}

pub struct Texture {
    pub w: usize,
    pub h: usize,
    pix: Vec<Vec4>,
    modified: Option<SystemTime>,
    bytes: u64,
}

fn read_png(path: &Path) -> Result<Texture> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    let modified = metadata.modified().ok();
    let mut d = png::Decoder::new(BufReader::new(file));
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().map_err(|e| e.to_string())?;
    let size = r.output_buffer_size().ok_or("PNG too large")?;
    let (w, h) = (r.info().width as usize, r.info().height as usize);
    if w > 8192 || h > 8192 || w * h > MAX_IMAGE_PIXELS {
        return Err("PNG exceeds 8192 per axis or 16 MP".into());
    }
    if r.info().animation_control.is_some() {
        return Err("sprite needs a still PNG".into());
    }
    let mut bytes = vec![0; size];
    let info = r.next_frame(&mut bytes).map_err(|e| e.to_string())?;
    let channels = info.color_type.samples();
    let lut: [f32; 256] = std::array::from_fn(|idx| {
        let x = idx as f32 / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    });
    let pix = bytes
        .chunks_exact(channels)
        .map(|v| {
            let rgb = if channels < 3 {
                Vec3::splat(lut[v[0] as usize])
            } else {
                vec3(lut[v[0] as usize], lut[v[1] as usize], lut[v[2] as usize])
            };
            let a = if channels == 2 || channels == 4 {
                v[channels - 1] as f32 / 255.
            } else {
                1.
            };
            (rgb * a).extend(a)
        })
        .collect();
    Ok(Texture {
        w,
        h,
        pix,
        modified,
        bytes: metadata.len(),
    })
}

fn sample(data: &[[f32; 4]], n: usize, x: f32, y: f32) -> Vec4 {
    let uv = vec2(x + 1., 1. - y) * (0.5 * (n - 1) as f32);
    let i = uv.x as usize;
    let j = uv.y as usize;
    let k = (i + 1).min(n - 1);
    let l = (j + 1).min(n - 1);
    // The solver returns straight linear RGB. Filter premultiplied texels
    // so the transparent border cannot darken a plume's fine tips.
    let at = |i: usize, j: usize| {
        let v = Vec4::from_array(data[j * n + i]);
        (v.truncate() * v.w).extend(v.w)
    };
    let ux = uv.x - i as f32;
    at(i, j)
        .lerp(at(k, j), ux)
        .lerp(at(i, l).lerp(at(k, l), ux), uv.y - j as f32)
}

/// Depth and mask tests are independent of the expression. Batch only
/// surviving pixels, keeping scratch space bounded even at export sizes.
fn field(c: &mut Canvas, b: &Brush, prog: &strike_field::Program) {
    #[derive(Default)]
    struct Block {
        x: [f32; 8],
        y: [f32; 8],
        coverage: [f32; 8],
        pixel: [u32; 8],
        values: [f32; 8],
        len: usize,
    }

    if b.r <= 0. {
        return;
    }
    let seed = (b.l.seed % 65536) as f32;
    let flush = |c: &mut Canvas, blocks: &mut [Block]| {
        let evaluate = |block: &mut Block| {
            block.values = prog.eval8(block.x, block.y, b.t, seed);
        };
        if blocks.len() >= 256 {
            blocks.par_iter_mut().with_min_len(64).for_each(evaluate);
        } else {
            blocks.iter_mut().for_each(evaluate);
        }
        for block in blocks {
            for (n, &value) in block.values[..block.len].iter().enumerate() {
                if value <= 0. {
                    continue;
                }
                let alpha = value.min(1.);
                let color = if b.rgb == b.accent {
                    b.rgb
                } else {
                    b.rgb.lerp(b.accent, alpha)
                };
                c.blend_pixel(
                    block.pixel[n] as usize,
                    color * value.clamp(1., 128.),
                    alpha * block.coverage[n],
                );
            }
        }
    };
    let mut blocks = Vec::new();
    let mut block = Block::default();
    let mut sample = |c: &mut Canvas, i: usize, z: f32, uv: Vec2| {
        let coverage = c.coverage(i, z);
        if z < 0.05 || coverage <= 0. {
            return;
        }
        let n = block.len;
        block.x[n] = uv.x;
        block.y[n] = uv.y;
        block.coverage[n] = coverage;
        block.pixel[n] = i as u32;
        block.len += 1;
        if block.len == 8 {
            blocks.push(std::mem::take(&mut block));
            if blocks.len() == 2048 {
                flush(c, &mut blocks);
                blocks.clear();
            }
        }
    };
    if b.l.plane == Plane::Face {
        c.quad_pixels(b.pos, Vec2::splat(b.r), b.angle, b.l.bounds, sample);
    } else {
        let [left, bottom, right, top] = b.l.bounds;
        let rot = turn(-b.angle);
        let extent = vec2(left.abs().max(right), bottom.abs().max(top)).length() * b.r;
        surfaces::plane_pixels(c, b, extent, |c, i, z, uv, _| {
            let p = rot.rotate(uv) / b.r;
            if p.x >= left && p.x <= right && p.y >= bottom && p.y <= top {
                sample(c, i, z, p);
            }
        });
    }
    if block.len != 0 {
        blocks.push(block);
    }
    flush(c, &mut blocks);
}

pub fn paint(c: &mut Canvas, b: &Brush, res: &mut Resources, base: &Path) -> Result<()> {
    let l = b.l;
    match l.kind {
        Kind::Field => {
            let prog = l.program.as_ref().ok_or("field needs an expression")?;
            field(c, b, prog);
        }
        Kind::Sprite => {
            let path = base.join(l.path.as_ref().ok_or("sprite needs a PNG path")?);
            let metadata =
                fs::metadata(&path).map_err(|e| format!("{} ({}): {e}", l.id, path.display()))?;
            if !metadata.is_file() {
                return Err(format!(
                    "{}: expected a regular PNG file at {}",
                    l.id,
                    path.display()
                ));
            }
            let stamp = metadata.modified().ok();
            if stamp.is_none()
                || res
                    .images
                    .get(&path)
                    .is_none_or(|p| p.modified != stamp || p.bytes != metadata.len())
            {
                res.images.remove(&path);
                let tex =
                    read_png(&path).map_err(|e| format!("{} ({}): {e}", l.id, path.display()))?;
                if res.images.len() >= 256
                    || res.images.values().map(|t| t.pix.len()).sum::<usize>() + tex.pix.len()
                        > MAX_IMAGE_PIXELS
                {
                    res.images.clear()
                }
                res.images.insert(path.clone(), tex);
            }
            let image = &res.images[&path];
            let size = vec2(image.w as f32, image.h as f32);
            let dissolve = l.dissolve.at(b.t);
            c.quad(b.pos, b.r * size / size.max_element(), b.angle, |x, y| {
                let coord = vec2(x + 1., 1. - y) * size * 0.5 - 0.5;
                let v = canvas::sample4(&image.pix, image.w, image.h, coord);
                if v.w < 0.001 {
                    return (Vec3::ZERO, 0.);
                }
                let rgb = v.truncate() / v.w * b.rgb;
                if dissolve == 0. {
                    return (rgb, v.w);
                }
                let field =
                    noise(x * 6., y * 6., l.seed) * 0.7 + noise(x * 18., y * 18., l.seed) * 0.3;
                let d = field - (dissolve * 1.12 - 0.06);
                (
                    rgb + b.accent * 2. * smooth(0.08, 0., d),
                    v.w * smooth(-0.02, 0.02, d),
                )
            });
        }
        _ => {
            let key = FlowKey::for_layer(l)?;
            if res.flows.get(&l.id).is_none_or(|(k, _)| *k != key) {
                res.flows.remove(&l.id);
                reserve_cells(res, l.grid * l.grid);
                res.flows.insert(l.id.clone(), (key, key.build()));
            }
            let data = res.flows.get_mut(&l.id).unwrap().1.seek(b.seconds);
            let offset = Vec3::from_array(c.cam.up()) * b.angle.cos()
                - Vec3::from_array(c.cam.right()) * b.angle.sin();
            let pos = if l.kind == Kind::Ink {
                b.pos
            } else {
                b.pos + offset * (0.7 * b.r)
            };
            c.quad(pos, Vec2::splat(b.r), b.angle, |x, y| {
                let v = sample(data, l.grid, x, y);
                (v.truncate() * b.rgb / v.w.max(1e-8), v.w)
            });
        }
    }
    let pulse = b.envelope(0.18, 0.45);
    if l.kind == Kind::Fire {
        c.light(
            b.pos + Vec3::Y * 0.38 * b.r,
            vec3(1., 0.23, 0.025) * b.rgb,
            b.r * 1.3,
            pulse * (1.1 + 0.17 * (b.seconds * 34.).sin()) * l.spill,
        )
    } else {
        b.light(c, b.pos, b.r * 1.5, pulse)
    }
    Ok(())
}
