//! One pass at a glance. Read one published proof at a time, in manifest order.
use crate::review::picture::{Color, INK, Image, MINT, MUTED, PAPER};
use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
};
use strikeframe::scene::Result;

pub(super) struct Tile {
    pub(super) name: String,
    pub(super) preview: Option<PathBuf>,
    pub(super) state: String,
}

const GAP: usize = 12;
const MATTE: Color = [30, 37, 48, 255];
const ALERT: Color = [255, 137, 118, 255];

// Preserve the complete, case-sensitive ID. Prefer breaks at separators when
// that still fits the same number of lines. All batch identifiers are ASCII.
fn lines(mut name: &str, width: usize) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if name.is_empty() {
            return None;
        }
        let mut end = width.min(name.len());
        if end < name.len()
            && let Some(split) = name[..end].rfind(['_', '-'])
            && split + 1 >= width / 2
            && name[split + 1..].len().div_ceil(width) < name.len().div_ceil(width)
        {
            end = split + 1;
        }
        let (line, rest) = name.split_at(end);
        name = rest;
        Some(line)
    })
}

pub(super) fn write(path: &Path, pass: &str, tiles: &[Tile]) -> Result<()> {
    let n = tiles.len();
    if !(1..=128).contains(&n) {
        return Err("a board needs 1..128 shots".into());
    }
    let valid = |s: &str| s.is_ascii() && (1..=64).contains(&s.len());
    if !valid(pass) || tiles.iter().any(|t| !valid(&t.name)) {
        return Err("invalid batch label".into());
    }

    let cols = if n == 3 {
        3
    } else {
        (n as f32).sqrt().ceil() as usize
    };
    let rows = n.div_ceil(cols);
    let w = (1200 / cols).clamp(180, 540);
    let h = w * 2 / 3;
    let width = cols * (w + GAP) + GAP;
    let count = format!("{n} SHOT{}", if n == 1 { "" } else { "S" });
    let right = width - GAP - 12 * count.len();
    let title = GAP + 66;
    let title_width = (right - title - GAP) / 12;
    let header = 24 + 18 * pass.len().div_ceil(title_width);

    // Balance incomplete rows instead of stranding a single shot at the end.
    let indent = if n >= 100 { 48 } else { 36 };
    let mut layout = Vec::with_capacity(rows);
    let mut height = header;
    let mut start = 0;
    for row in 0..rows {
        let len = n / rows + usize::from(row < n % rows);
        let end = start + len;
        let longest = tiles[start..end]
            .iter()
            .map(|t| t.name.len())
            .max()
            .unwrap();
        let scale = if w >= 280 && longest * 18 <= w - indent {
            3
        } else {
            2
        };
        let chars = (w - indent) / (scale * 6);
        let bar = 14 + scale * 9 * longest.div_ceil(chars);
        layout.push((start..end, height, bar, chars, scale));
        height += bar + h + GAP;
        start = end;
    }
    if width * height > 7_000_000 {
        return Err("board exceeds 7 MP".into());
    }
    let mut out = Image::new(width, height, INK);
    out.text(GAP, 14, "PASS", 2, MINT);
    for (i, s) in lines(pass, title_width).enumerate() {
        out.text(title, 14 + i * 18, s, 2, PAPER);
    }
    out.text(right, 14, &count, 2, MUTED);
    out.rect(GAP, header - 1, width - 2 * GAP, 1, MATTE);

    for (range, y, bar, chars, scale) in layout {
        let left = GAP + (cols - range.len()) * (w + GAP) / 2;
        for (col, i) in range.enumerate() {
            let tile = &tiles[i];
            let x = left + col * (w + GAP);
            let color = if tile.state == "failed" { ALERT } else { MINT };
            let label_y = y + bar - 5 - 9 * scale * tile.name.len().div_ceil(chars);
            out.text(
                x,
                label_y + 7 * scale - 14,
                &format!("{:02}", i + 1),
                2,
                color,
            );
            for (line, s) in lines(&tile.name, chars).enumerate() {
                out.text(x + indent, label_y + line * scale * 9, s, scale, PAPER);
            }
            let y = y + bar;
            let (msg, color) = match (tile.state.as_str(), &tile.preview) {
                ("failed", _) => ("FAILED", ALERT),
                (_, Some(p)) if frame(&mut out, p, x, y, w, h).is_some() => continue,
                (_, Some(_)) => ("MISSING", ALERT),
                ("paused", _) => ("PAUSED", MUTED),
                ("running", _) => ("RUNNING", MUTED),
                ("queued", _) => ("QUEUED", MUTED),
                _ => ("NO PREVIEW", MUTED),
            };
            out.rect(x, y, w, h, MATTE);
            out.text(x + (w - msg.len() * 12) / 2, y + h / 2 - 7, msg, 2, color);
        }
    }
    out.save(path)
}

// An exact box filter when shrinking, linear interpolation when enlarging.
// Measure overlaps in units of 1 / (2 * dst) source pixels so even a tiny
// bright point in a large frame contributes the right amount.
fn weights(i: usize, src: usize, dst: usize) -> impl Iterator<Item = (usize, u64)> {
    let unit = 2 * dst;
    let radius = src.max(dst);
    let left = ((2 * i + 1) * src)
        .saturating_sub(radius)
        .min(src * unit - 2 * radius);
    let right = left + 2 * radius;
    (left / unit..right.div_ceil(unit)).map(move |j| {
        let overlap = right.min((j + 1) * unit) - left.max(j * unit);
        (j, overlap as u64)
    })
}

fn frame(out: &mut Image, path: &Path, x: usize, y: usize, w: usize, h: usize) -> Option<()> {
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
        return None;
    }
    let mut decoder = png::Decoder::new(BufReader::new(File::open(path).ok()?));
    decoder.set_limits(png::Limits { bytes: 1024 * 1024 });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let (sw, sh) = decoder.read_header_info().ok()?.size();
    if sw.max(sh) > 4096 || sw * sh > 9_000_000 {
        return None;
    }
    let mut reader = decoder.read_info().ok()?;
    if reader.info().animation_control.is_some() || reader.info().interlaced {
        return None;
    }
    let channels = reader.output_color_type().0.samples();

    let (sw, sh) = (sw as usize, sh as usize);
    let scale = (w as f32 / sw as f32).min(h as f32 / sh as f32);
    let dw = ((sw as f32 * scale).round() as usize).clamp(1, w);
    let dh = ((sh as f32 * scale).round() as usize).clamp(1, h);
    let x = x + (w - dw) / 2;
    let y = y + (h - dh) / 2;
    let area = 4 * sw.max(dw) as u64 * sh.max(dh) as u64 * 255;
    let columns: Vec<_> = (0..dw)
        .map(|u| weights(u, sw, dw).collect::<Vec<_>>())
        .collect();
    // Native proofs are noninterlaced. A box shares at most one source
    // scanline with its neighbor, a linear enlargement at most two.
    let mut cache = [vec![[0_u32; 3]; dw], vec![[0_u32; 3]; dw]];
    let mut next = 0;
    let mut sums = vec![[0_u64; 3]; dw];
    for v in 0..dh {
        sums.fill([0; 3]);
        for (row, wy) in weights(v, sh, dh) {
            let scan = &mut cache[row % 2];
            if row == next {
                let source = reader.next_row().ok()??;
                next += 1;
                scan.fill([0; 3]);
                for (rgb, taps) in scan.iter_mut().zip(&columns) {
                    for &(col, wx) in taps {
                        let p = &source.data()[channels * col..];
                        let a = u32::from(p[channels - 1]);
                        for k in 0..3 {
                            let color = if channels == 2 { p[0] } else { p[k] };
                            rgb[k] += wx as u32
                                * (a * u32::from(color) + (255 - a) * u32::from(MATTE[k]));
                        }
                    }
                }
            }
            for (sum, rgb) in sums.iter_mut().zip(scan) {
                for k in 0..3 {
                    sum[k] += u64::from(rgb[k]) * wy;
                }
            }
        }
        let pos = 4 * ((y + v) * out.w + x);
        for (dst, sum) in out.pixels[pos..]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&sums)
        {
            for k in 0..3 {
                dst[k] = ((sum[k] + area / 2) / area) as u8;
            }
        }
    }
    reader.finish().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_ids_survive_wrapping_and_render_with_case() {
        let id = "Ice_Valley-fire_03_qP".repeat(3);
        for width in 10..64 {
            let parts = lines(&id, width).collect::<Vec<_>>();
            assert_eq!(parts.concat(), id);
            assert_eq!(parts.len(), id.len().div_ceil(width));
            assert!(parts.iter().all(|s| s.len() <= width));
        }
        let mut glyphs = std::collections::HashSet::new();
        for c in "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-".chars() {
            let mut im = Image::new(6, 9, INK);
            im.text(0, 0, &c.to_string(), 1, PAPER);
            assert!(
                im.pixels != INK.repeat(54) && glyphs.insert(im.pixels),
                "{c}"
            );
        }
    }

    #[test]
    fn tiny_and_wide_proofs_keep_their_aspect_and_alpha() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("proof.png");
        let mut im = Image::new(6, 6, INK);
        let opaque = [8, 113, 238, 255];
        let pixels = [[255, 0, 0, 0], opaque].concat();
        strike_media::png(&p, 2, 1, &pixels).unwrap();
        frame(&mut im, &p, 0, 0, 6, 6).unwrap();
        for (row, line) in im.pixels.as_chunks::<24>().0.iter().enumerate() {
            if (1..4).contains(&row) {
                assert_eq!(line[..4], MATTE);
                assert_eq!(line[20..], opaque);
            } else {
                assert_eq!(line.as_slice(), INK.repeat(6));
            }
        }
        // Shrinking transparent red with opaque blue cannot create a red fringe.
        frame(&mut im, &p, 1, 1, 1, 1).unwrap();
        assert_eq!(&im.pixels[28..32], &[19, 75, 143, 255]);
    }

    #[test]
    fn vertical_filter_reuses_only_the_two_latest_rows() {
        for (src, dst) in [
            (1, 540),
            (2, 360),
            (17, 200),
            (256, 200),
            (4096, 1),
            (4096, 120),
        ] {
            let mut next = 0;
            for y in 0..dst {
                let mut total = 0;
                for (row, weight) in weights(y, src, dst) {
                    assert!(row <= next && next - row <= 2 && row < src);
                    next = next.max(row + 1);
                    total += weight;
                }
                assert_eq!(total, 2 * src.max(dst) as u64);
            }
            assert_eq!(next, src);
        }
    }

    #[test]
    fn broken_and_failed_shots_cannot_replace_their_neighbors() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let file = dir.join("green.png");
        let color = [1, 240, 60, 255];
        strike_media::png(&file, 3, 2, &color.repeat(6)).unwrap();
        let damaged = dir.join("partial.png");
        let bytes = std::fs::read(&file).unwrap();
        std::fs::write(&damaged, &bytes[..bytes.len() - 10]).unwrap();
        let tiles = (0..13)
            .map(|i| Tile {
                name: format!("{}_{}", "a".repeat(61), i),
                state: if i == 1 { "failed" } else { "waiting" }.into(),
                preview: Some(if i == 2 {
                    damaged.clone()
                } else {
                    file.clone()
                }),
            })
            .collect::<Vec<_>>();
        let output = dir.join("review.png");
        assert!(write(&output, "pass", &[]).is_err());
        write(&output, &"p".repeat(64), &tiles).unwrap();
        let mut reader = png::Decoder::new(BufReader::new(File::open(&output).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        let (w, h) = (info.width as usize, info.height as usize);
        assert!((1160..=1440).contains(&w));
        assert!(w * h < 7_000_000);
        let colored = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p == color)
            .count();
        assert_eq!(colored, 11 * 300 * 200);
        // First row, manifest order. Both invalid previews had access to green.
        for (i, visible) in [true, false, false, true].into_iter().enumerate() {
            let offset = 4 * (w * 150 + GAP + i * (300 + GAP) + 20);
            assert_eq!(pixels[offset..offset + 4] == color, visible);
        }
    }
}
