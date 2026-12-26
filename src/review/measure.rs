//! Review uses max absolute byte delta over premultiplied sRGB and alpha.
//! This ignores hidden RGB in transparent regions and catches opacity-only edits.
use super::picture::Image;
use serde::Serialize;

#[derive(Serialize, Default)]
pub struct Delta {
    pub nonzero_pixels: usize,
    pub changed_pixels: usize,
    pub changed_pct: f32,
    pub bounds: Option<[usize; 4]>,
    pub edges: Vec<&'static str>,
    pub mean_delta: f32,
    pub max_delta: u8,
    pub white_pct: f32,
    pub clipped_pixels: usize,
    pub clipped_pct: f32,
    #[serde(skip)]
    pub energy: u64,
    #[serde(skip)]
    focus: [usize; 2],
}

pub fn rounded(x: f32) -> f32 {
    (x * 1000.).round() / 1000.
}

fn visible([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    if a == 255 {
        return [r, g, b, a];
    }
    let scale = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
    [scale(r), scale(g), scale(b), a]
}

impl Delta {
    pub fn between(before: &[u8], after: &[u8], w: usize, mut map: Option<&mut [u8]>) -> Self {
        let n = after.len() / 4;
        let h = n / w;
        let mut result = Self::default();
        let mut borders = [false; 4];
        let mut centroid = [0_u64; 2];
        let mut bounds = [w, h, 0, 0];
        let mut sum = 0_u64;
        let mut white = 0_u64;
        let mut hot = [0_u64; 2];
        for (i, (&a, &b)) in before
            .as_chunks::<4>()
            .0
            .iter()
            .zip(after.as_chunks::<4>().0)
            .enumerate()
        {
            if a == b {
                continue;
            }
            let a = visible(a);
            let b = visible(b);
            let d = (0..4).map(|k| a[k].abs_diff(b[k])).max().unwrap();
            if d == 0 {
                continue;
            }
            result.nonzero_pixels += 1;
            result.max_delta = result.max_delta.max(d);
            sum += u64::from(d);
            if let Some(image) = map.as_mut() {
                // A fixed square-root curve brings out subtle image edits.
                let v = (f32::from(d) / 255.).sqrt();
                let c = [
                    (300. * v) as u8,
                    (255. * v * v) as u8,
                    (140. * v + 200. * v * (1. - v)) as u8,
                    255,
                ];
                image[i * 4..i * 4 + 4].copy_from_slice(&c);
            }
            if d < 8 {
                continue;
            }
            let (x, y) = (i % w, i / w);
            result.changed_pixels += 1;
            bounds[0] = bounds[0].min(x);
            bounds[1] = bounds[1].min(y);
            bounds[2] = bounds[2].max(x);
            bounds[3] = bounds[3].max(y);
            if d > 48 {
                borders[0] |= x == 0;
                borders[1] |= y == 0;
                borders[2] |= x + 1 == w;
                borders[3] |= y + 1 == h;
            }
            if b[..3].iter().all(|&v| v >= 250) {
                white += 1;
                hot[0] += x as u64;
                hot[1] += y as u64;
            }
            if b[..3].contains(&255) {
                result.clipped_pixels += 1;
            }
            // Bright, high-contrast cores outweigh low-amplitude bloom.
            let weight =
                u64::from(d).pow(2) * (1 + u64::from(b[0]) + u64::from(b[1]) + u64::from(b[2]));
            result.energy += weight;
            centroid[0] += weight * x as u64;
            centroid[1] += weight * y as u64;
        }
        result.bounds = (result.changed_pixels != 0).then_some(bounds);
        result.edges = ["left", "top", "right", "bottom"]
            .into_iter()
            .zip(borders)
            .filter_map(|(name, b)| b.then_some(name))
            .collect();
        let pct = |k| rounded(k as f32 * 100. / n as f32);
        result.changed_pct = pct(result.changed_pixels);
        result.clipped_pct = pct(result.clipped_pixels);
        result.white_pct = pct(white as usize);
        // Frame the hot contact point even when a broad ribbon dominates.
        result.focus = if white >= 8 {
            hot.map(|k| (k / white) as usize)
        } else {
            centroid.map(|k| (k / result.energy.max(1)) as usize)
        };
        result.mean_delta = rounded(sum as f32 / n as f32);
        result
    }

    /// Native pixels, no gain, grade or sampling changes.
    pub fn detail(&self, pixels: &[u8], (w, h): (u32, u32)) -> (Image, [usize; 4]) {
        let (w, h) = (w as usize, h as usize);
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let origin = |n, full: usize, width: usize| {
            let center: usize = self.focus[n];
            center.saturating_sub(width / 2).min(full - width)
        };
        let (x, y) = (origin(0, w, cw), origin(1, h, ch));
        let mut image = Image::new(cw, ch, [0; 4]);
        for (v, row) in image.pixels.chunks_exact_mut(cw * 4).enumerate() {
            let start = ((v + y) * w + x) * 4;
            row.copy_from_slice(&pixels[start..start + cw * 4]);
        }
        (image, [x, y, x + cw - 1, y + ch - 1])
    }
}

pub const GUIDE: &str = "Times in seconds. Delta = maximum byte difference across premultiplied sRGB and alpha. Nonzero counts any delta. Changed and bounds use delta >= 8. Edges use delta > 48. Bounds are inclusive [left,top,right,bottom] pixels. White is RGB >= 250, clipped is any RGB channel at 255 among changed pixels. Percentages use full image area.";
