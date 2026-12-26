//! A plate is the untouched background of a finished transparent render.
//! Keep source-over and filtering in premultiplied display-space RGBA, exactly
//! as for the PNGs from an external compositing workflow.
use super::{Plate, Result, Scene, Vec4, vec2};
use crate::scene::{self, MAX_PNG_BYTES};
use rayon::prelude::*;
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};

fn read(path: &Path) -> Result<Vec<u8>> {
    let size = scene::Plate::file_size(path)?;
    let mut bytes = Vec::with_capacity(size as usize);
    File::open(path)
        .and_then(|f| f.take(MAX_PNG_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("plate {}: {e}", path.display()))?;
    if bytes.len() as u64 != size {
        return Err(format!(
            "plate {}: file changed during read",
            path.display()
        ));
    }
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> Result<(Vec<u8>, (u32, u32))> {
    let mut d = png::Decoder::new(Cursor::new(bytes));
    d.set_ignore_text_chunk(true);
    d.set_ignore_iccp_chunk(true);
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().map_err(|e| e.to_string())?;
    let (w, h) = r.info().size();
    if w > 4096 || h > 4096 || w * h > 9_000_000 {
        return Err("PNG exceeds 4096 per axis or 9 MP".into());
    }
    if r.info().animation_control.is_some() {
        return Err("expected a still PNG. Use frames=N for a numbered directory".into());
    }
    let mut rgba = vec![0; (w * h * 4) as usize];
    let info = r.next_frame(&mut rgba).map_err(|e| e.to_string())?;
    r.finish().map_err(|e| e.to_string())?;
    let channels = info.color_type.samples();
    // Expand backwards so the source and destination can share one allocation.
    if channels < 4 {
        for i in (0..(w * h) as usize).rev() {
            let src = &rgba[i * channels..];
            let pixel = match channels {
                1 => [src[0], src[0], src[0], 255],
                2 => [src[0], src[0], src[0], src[1]],
                _ => [src[0], src[1], src[2], 255],
            };
            rgba[4 * i..][..4].copy_from_slice(&pixel);
        }
    }
    Ok((rgba, (w, h)))
}

/// Return the exact PNG bytes validated, for a durable snapshot.
pub fn checked_plate_png(path: &Path) -> Result<Vec<u8>> {
    let bytes = read(path)?;
    decode(&bytes).map_err(|e| format!("plate {}: {e}", path.display()))?;
    Ok(bytes)
}

impl scene::Plate {
    /// Validate the complete range before starting a long export. Keep just
    /// one checksum per PNG, even for a multi-gigabyte directory.
    pub fn checked(&self, base: &Path) -> Result<Self> {
        self.preflight(base)?;
        let mut plate = self.clone();
        let mut total = 0;
        plate.checksums = self
            .files(base)
            .map(|path| {
                let bytes = checked_plate_png(&path)?;
                total += bytes.len() as u64;
                if total > scene::MAX_PLATE_BYTES {
                    return Err(format!(
                        "{}: plate exceeds 4 GiB. Trim the frame range",
                        self.id
                    ));
                }
                Ok(crc32fast::hash(&bytes))
            })
            .collect::<Result<_>>()?;
        Ok(plate)
    }
}

impl Plate {
    pub(super) fn load(&mut self, scene: &Scene, time: f32) -> Result<()> {
        let config = scene
            .plate
            .as_ref()
            .ok_or("view needs a plate. Match both backgrounds or use --transparent")?;
        let (path, expected) = config.at(&scene.base, time);
        let bytes = read(&path)?;
        if expected.is_some_and(|crc| crc32fast::hash(&bytes) != crc) {
            return Err(format!(
                "plate {}: PNG changed after preflight. Retry with stable inputs",
                path.display()
            ));
        }
        // One cached picture. Compare content, even on filesystems with coarse mtimes.
        if self.encoded.as_ref() == Some(&bytes) {
            return Ok(());
        }
        let (pixels, size) =
            decode(&bytes).map_err(|e| format!("plate {}: {e}", path.display()))?;
        self.clean = if size == self.size {
            pixels
        } else {
            let mut resized = vec![0; (self.size.0 * self.size.1 * 4) as usize];
            resample(
                &pixels,
                size,
                &mut resized,
                self.size,
                (0.5, 0.5, 1.),
                false,
            );
            resized
        };
        self.encoded = Some(bytes);
        Ok(())
    }

    pub(super) fn composite(
        &self,
        config: &scene::Plate,
        time: f32,
        mut effect: Vec<u8>,
    ) -> Vec<u8> {
        let placement = (config.x.at(time), config.y.at(time), config.scale.at(time));
        if placement == (0.5, 0.5, 1.) {
            // No interpolation or second output buffer for native-resolution shots.
            for (src, dst) in effect
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(self.clean.as_chunks::<4>().0)
            {
                if src[3] == 0 {
                    *src = *dst;
                } else if src[3] < 255 && dst[3] != 0 {
                    // Integer weights keep channel rounding exact even at ties.
                    let a = u32::from(src[3]) * 255;
                    let b = u32::from(dst[3]) * (255 - u32::from(src[3]));
                    for k in 0..3 {
                        src[k] = ((u32::from(src[k]) * a + u32::from(dst[k]) * b + (a + b) / 2)
                            / (a + b)) as u8;
                    }
                    src[3] = ((a + b + 127) / 255) as u8;
                }
            }
            return effect;
        }
        let mut output = self.clean.clone();
        resample(&effect, self.size, &mut output, self.size, placement, true);
        output
    }
}

fn premul([r, g, b, a]: [u8; 4]) -> Vec4 {
    Vec4::new(r as f32, g as f32, b as f32, 1.) * a as f32
}

fn over(src: Vec4, dst: [u8; 4]) -> [u8; 4] {
    if src.w <= 0. || (dst[3] == 0 && src.w < 0.5) {
        return dst;
    }
    let out = src + premul(dst) * ((255. - src.w) / 255.);
    let [r, g, b] = (out.truncate() / out.w).to_array().map(|v| (v + 0.5) as u8);
    [r, g, b, (out.w + 0.5) as u8]
}

fn resample(
    pixels: &[u8],
    (w, h): (u32, u32),
    out: &mut [u8],
    (width, height): (u32, u32),
    (cx, cy, scale): (f32, f32, f32),
    overlay: bool,
) {
    let texels = pixels.as_chunks::<4>().0;
    let (w, h) = (w as i32, h as i32);
    let sample = |x: i32, y: i32| {
        if overlay && (x < 0 || x >= w || y < 0 || y >= h) {
            return Vec4::ZERO;
        }
        premul(texels[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize])
    };
    let size = vec2(w as f32, h as f32);
    let output = vec2(width as f32, height as f32);
    let step = size / (output * scale);
    let center = vec2(cx, cy) * output;
    let origin = (size - 1.) * 0.5 + (0.5 - center) * step;
    out.par_chunks_exact_mut(width as usize * 4)
        .enumerate()
        .for_each(|(j, row)| {
            let v = origin.y + j as f32 * step.y;
            let y = v.floor() as i32;
            if overlay && (y < -1 || y >= h) {
                return;
            }
            for (i, dst) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let u = origin.x + i as f32 * step.x;
                let x = u.floor() as i32;
                if overlay && (x < -1 || x >= w) {
                    continue;
                }
                let tx = u - x as f32;
                let top = sample(x, y).lerp(sample(x + 1, y), tx);
                let bottom = sample(x, y + 1).lerp(sample(x + 1, y + 1), tx);
                *dst = over(top.lerp(bottom, v - y as f32), *dst);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use png::{BitDepth, ColorType, Encoder};

    #[test]
    fn expand_rgb_gray_alpha_and_palette() {
        for (color, depth, data, expected) in [
            (
                ColorType::Rgb,
                BitDepth::Eight,
                &[8, 9, 30, 78, 99, 120][..],
                [8, 9, 30, 255, 78, 99, 120, 255],
            ),
            (
                ColorType::Grayscale,
                BitDepth::Eight,
                &[78, 23],
                [78, 78, 78, 255, 23, 23, 23, 255],
            ),
            (
                ColorType::GrayscaleAlpha,
                BitDepth::Sixteen,
                &[12, 8, 95, 9, 30, 17, 45, 10],
                [12, 12, 12, 95, 30, 30, 30, 45],
            ),
            (
                ColorType::Indexed,
                BitDepth::Eight,
                &[0, 1],
                [47, 33, 190, 0, 9, 81, 14, 116],
            ),
        ] {
            let mut buf = Vec::new();
            let mut encoder = Encoder::new(&mut buf, 2, 1);
            encoder.set_color(color);
            encoder.set_depth(depth);
            if color == ColorType::Indexed {
                encoder.set_palette(&[47, 33, 190, 9, 81, 14]);
                encoder.set_trns(&[0, 116]);
            }
            encoder
                .write_header()
                .unwrap()
                .write_image_data(data)
                .unwrap();
            assert_eq!(decode(&buf).unwrap().0, expected);
        }
    }

    #[test]
    fn refuse_animated_or_oversized_png() {
        for (width, err) in [(4097, "4096"), (1, "still PNG")] {
            let mut buf = Vec::new();
            let mut encoder = Encoder::new(&mut buf, width, 1);
            if width == 1 {
                encoder.set_animated(1, 0).unwrap();
            }
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&vec![1; width as usize])
                .unwrap();
            let message = decode(&buf).unwrap_err();
            assert!(message.contains(err), "{message}");
        }
    }
}
