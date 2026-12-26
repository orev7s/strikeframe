//! Multiscale, linear-light bloom and straight-alpha sRGB output.
use super::*;
use rayon::prelude::*;
use std::sync::OnceLock;

#[derive(Debug)]
struct Level {
    w: usize,
    h: usize,
    p: Vec<Vec4>,
}

fn reduce(p: &[Vec4], w: usize, h: usize, base: Option<&[Vec4]>) -> Level {
    let nw = w.div_ceil(2);
    let nh = h.div_ceil(2);
    let mut dest = Vec::with_capacity(nw * nh);
    let extract = |i: usize| {
        if let Some(original) = base {
            // Only the delta above the static plate contributes to the glow.
            let rgb = (p[i] - original[i]).truncate().max(Vec3::ZERO);
            let peak = rgb.max_element();
            let radiance = rgb * ((peak - 0.12).max(0.) / (peak + 0.28)).min(1.);
            radiance.min(Vec3::splat(16.)).extend(0.)
        } else {
            p[i]
        }
    };
    for y in (0..h).step_by(2) {
        let a = w * y;
        let b = w * (y + 1).min(h - 1);
        for x in (0..w).step_by(2) {
            let k = (x + 1).min(w - 1);
            dest.push((extract(a + x) + extract(a + k) + extract(b + x) + extract(b + k)) * 0.25);
        }
    }
    Level {
        w: nw,
        h: nh,
        p: dest,
    }
}

fn blur(l: &mut Level) {
    let (w, h) = (l.w, l.h);
    let mut tmp = vec![Vec4::ZERO; w * h];
    for (y, row) in l.p.chunks_exact(w).enumerate() {
        for x in 0..w {
            tmp[y * w + x] = row[x] * 0.375
                + (row[x.saturating_sub(1)] + row[(x + 1).min(w - 1)]) * 0.25
                + (row[x.saturating_sub(2)] + row[(x + 2).min(w - 1)]) * 0.0625;
        }
    }
    for y in 0..h {
        let a = y.saturating_sub(1) * w;
        let b = (y + 1).min(h - 1) * w;
        let c = y.saturating_sub(2) * w;
        let d = (y + 2).min(h - 1) * w;
        for x in 0..w {
            l.p[y * w + x] = tmp[y * w + x] * 0.375
                + (tmp[a + x] + tmp[b + x]) * 0.25
                + (tmp[c + x] + tmp[d + x]) * 0.0625;
        }
    }
}

fn add_glow(dst: &mut [Vec4], w: usize, src: &Level, gain: f32) {
    let work = |y: usize, row: &mut [Vec4]| {
        let y0 = ((y as f32) * 0.5 - 0.25).max(0.);
        let v = y0 as usize;
        let q = (v + 1).min(src.h - 1) * src.w;
        let k = v * src.w;
        let fy = y0 - v as f32;
        let mut left = src.p[k].lerp(src.p[q], fy);
        for (x, chunk) in row.chunks_mut(2).enumerate() {
            let x1 = (x + 1).min(src.w - 1);
            let right = src.p[k + x1].lerp(src.p[q + x1], fy);
            let prev = x.saturating_sub(1);
            chunk[0] += left.lerp(src.p[k + prev].lerp(src.p[q + prev], fy), 0.25) * gain;
            if let Some(p) = chunk.get_mut(1) {
                *p += left.lerp(right, 0.25) * gain
            }
            left = right;
        }
    };
    if dst.len() > 200_000 {
        dst.par_chunks_mut(w)
            .enumerate()
            .for_each(|(y, row)| work(y, row))
    } else {
        for (y, row) in dst.chunks_mut(w).enumerate() {
            work(y, row)
        }
    }
}

fn bloom(buf: &mut [Vec4], plate: &Plate, strength: f32) {
    let (w, h) = (plate.size.0 as usize, plate.size.1 as usize);
    let mut pyramid = vec![reduce(buf, w, h, Some(&plate.colors))];
    while pyramid.len() < 7 {
        let l = pyramid.last().unwrap();
        if l.w.min(l.h) < 24 {
            break;
        }
        pyramid.push(reduce(&l.p, l.w, l.h, None))
    }
    let mut last = None;
    while let Some(mut level) = pyramid.pop() {
        blur(&mut level);
        if let Some(small) = last {
            add_glow(&mut level.p, level.w, &small, 0.83)
        }
        last = Some(level);
    }
    add_glow(buf, w, &last.unwrap(), strength * 0.45)
}

// Ordinary sprites and solid backgrounds use the exact sRGB transfer.
// The lit stage and HDR emission have a gentle highlight shoulder.
fn table(shoulder: bool) -> &'static [u8] {
    static MAPS: [OnceLock<Vec<u8>>; 2] = [OnceLock::new(), OnceLock::new()];
    MAPS[shoulder as usize].get_or_init(|| {
        let end = if shoulder { 131072 } else { 16384 };
        (0..=end)
            .map(|index| {
                let x = index as f32 / 16384.;
                let v = if !shoulder || x <= 0.88 {
                    x
                } else {
                    1. - 0.12 / (1. + (x - 0.88) / 0.12)
                };
                let s = if v <= 0.0031308 {
                    v * 12.92
                } else {
                    1.055 * v.powf(1. / 2.4) - 0.055
                };
                (s * 255. + 0.5) as u8
            })
            .collect()
    })
}

#[inline]
fn byte(map: &[u8], v: f32) -> u8 {
    map[((v * 16384. + 0.5) as usize).min(map.len() - 1)]
}

pub fn finish(mut buf: Vec<Vec4>, plate: &Plate, strength: f32) -> Vec<u8> {
    if strength > 0. {
        bloom(&mut buf, plate, strength)
    }
    encode(&buf, plate.bg)
}

pub(super) fn encode(buf: &[Vec4], bg: Backdrop) -> Vec<u8> {
    let matte = table(false);
    let light = table(!matches!(bg,Backdrop::Solid(c) if c.max_element()>0.88));
    let mut rgba = vec![0; buf.len() * 4];
    let transparent = bg.has_alpha();
    let process = |rgb: &[Vec4], bytes: &mut [u8]| {
        for (&pixel, out) in rgb.iter().zip(bytes.as_chunks_mut::<4>().0) {
            let v = pixel.truncate();
            let peak = v.max_element();
            let a = pixel.w;
            if !transparent {
                *out = [byte(light, v.x), byte(light, v.y), byte(light, v.z), 255];
            } else if peak <= a {
                // Preserve exact coverage for colored sprites and dark matter.
                let alpha = (a * 255. + 0.5) as u8;
                if alpha != 0 {
                    let c = v / a;
                    *out = [byte(matte, c.x), byte(matte, c.y), byte(matte, c.z), alpha];
                }
            } else {
                // Pure light has no opacity. Use the smallest alpha that can
                // carry the displayed color on a black sRGB canvas. Blend the
                // two representations smoothly where light intersects smoke.
                let rgb = v.to_array().map(|c| byte(light, c) as f32);
                let brightest = rgb[0].max(rgb[1]).max(rgb[2]);
                let surface = (a / peak).min(1.);
                let weight = surface * a;
                let alpha = 255. * weight + (1. - surface) * brightest.max(255. * a);
                if alpha >= 0.5 {
                    let rgb = if a == 0. {
                        rgb.map(|c| (c * (255. / alpha) + 0.5) as u8)
                    } else {
                        std::array::from_fn(|i| {
                            let diffuse = byte(matte, v[i] / a) as f32;
                            ((diffuse * weight + rgb[i] * (1. - surface)) * (255. / alpha) + 0.5)
                                as u8
                        })
                    };
                    let [r, g, b] = rgb;
                    *out = [r, g, b, (alpha + 0.5) as u8];
                }
            }
        }
    };
    if buf.len() > 160_000 {
        rgba.par_chunks_mut(4 * 16384)
            .zip(buf.par_chunks(16384))
            .for_each(|(out, src)| process(src, out));
    } else {
        process(buf, &mut rgba)
    }
    rgba
}
