//! Opaque glTF base color. Keep decoded texels compact, with one byte-to-linear
//! table for every image. A sampler belongs to a texture, not its source image.
use super::{Result, Vec2, Vec3, vec2};
use serde::Deserialize;
use std::{io::Cursor, sync::LazyLock};

pub(super) const MAX_PIXELS: usize = 4096 * 4096;
pub(super) const MAX_RESIDENT: usize = 128 << 20;
pub(super) const TOO_LARGE: &str = "over 128 MiB of active mesh textures. Reduce PNG sizes";

pub(super) struct Image {
    pub width: usize,
    pub height: usize,
    channels: usize,
    data: Vec<u8>,
}

impl Image {
    pub fn decode(bytes: &[u8], remaining: &mut usize, bytes_left: usize) -> Result<Self> {
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("expected an embedded PNG signature".into());
        }
        let mut decoder =
            png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: 8 << 20 });
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_ignore_text_chunk(true);
        decoder.ignore_checksums(false);
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let (w, h) = decoder
            .read_header_info()
            .map_err(|e| e.to_string())?
            .size();
        if w > 4096 || h > 4096 || (w * h) as usize > *remaining {
            return Err("reduce PNGs to 4096 per axis and 16777216 total pixels per GLB".into());
        }
        *remaining -= (w * h) as usize;
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        if reader.info().animation_control.is_some() {
            return Err("use a still PNG instead of APNG".into());
        }
        let size = reader.output_buffer_size().ok_or("PNG too large")?;
        if size > bytes_left {
            return Err(TOO_LARGE.into());
        }
        let mut data = vec![0; size];
        let info = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
        reader.finish().map_err(|e| e.to_string())?;
        Ok(Self {
            width: w as usize,
            height: h as usize,
            channels: info.color_type.samples(),
            data,
        })
    }

    pub fn bytes(&self) -> usize {
        self.data.len()
    }

    fn texel(&self, x: usize, y: usize) -> Vec3 {
        static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
            std::array::from_fn(|i| {
                let x = i as f32 / 255.;
                if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            })
        });
        let p = &self.data[(y * self.width + x) * self.channels..];
        let lut = &*LINEAR;
        // Alpha is ignored for OPAQUE, including texels with zero alpha.
        let r = lut[p[0] as usize];
        if self.channels <= 2 {
            Vec3::splat(r)
        } else {
            Vec3::new(r, lut[p[1] as usize], lut[p[2] as usize])
        }
    }
}

#[derive(Clone, Copy, Default)]
enum Wrap {
    #[default]
    Repeat,
    Mirror,
    Clamp,
}
impl Wrap {
    fn read(value: Option<u32>) -> Result<Self> {
        match value {
            Some(10497) | None => Ok(Self::Repeat),
            Some(33648) => Ok(Self::Mirror),
            Some(33071) => Ok(Self::Clamp),
            Some(x) => Err(format!(
                "invalid wrap mode {x}. Use repeat, mirror or clamp"
            )),
        }
    }

    // Reduce before scaling so even very large tiled coordinates are safe.
    fn coordinate(self, u: f32, size: usize) -> f32 {
        let t = match self {
            Self::Repeat => u - u.floor(),
            Self::Mirror => 1. - (u.rem_euclid(2.) - 1.).abs(),
            Self::Clamp => u.clamp(0., 1.),
        };
        t * size as f32
    }

    fn taps(self, p: f32, size: usize) -> (usize, usize, f32) {
        // The texel center is half a pixel inside its boundary. At a repeat
        // seam the bilinear footprint straddles the last and first texels.
        let x = p - 0.5;
        let i = x.floor() as i32;
        let edge = |k: i32| match self {
            Self::Repeat => k.rem_euclid(size as i32) as usize,
            _ => k.clamp(0, size as i32 - 1) as usize,
        };
        (edge(i), edge(i + 1), x - x.floor())
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct SamplerDef {
    wrap_s: Option<u32>,
    wrap_t: Option<u32>,
    mag_filter: Option<u32>,
    min_filter: Option<u32>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Sampler {
    s: Wrap,
    t: Wrap,
    nearest_mag: bool,
    nearest_min: bool,
}

impl SamplerDef {
    pub fn read(&self) -> Result<Sampler> {
        Ok(Sampler {
            s: Wrap::read(self.wrap_s)?,
            t: Wrap::read(self.wrap_t)?,
            nearest_mag: match self.mag_filter {
                Some(9728) => true,
                Some(9729) | None => false,
                Some(x) => return Err(format!("invalid magFilter {x}. Use nearest or linear")),
            },
            // glTF section 3.8.4.2 specifies these level-zero fallbacks.
            nearest_min: match self.min_filter {
                Some(9728 | 9984 | 9986) => true,
                Some(9729 | 9985 | 9987) | None => false,
                Some(x) => return Err(format!("invalid minFilter {x}. Use nearest or linear")),
            },
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Texture {
    pub image: usize,
    pub sampler: Sampler,
}

impl Sampler {
    pub fn mixed(self) -> bool {
        self.nearest_min != self.nearest_mag
    }

    pub fn sample(self, image: &Image, uv: Vec2, gradients: Option<[Vec2; 2]>) -> Vec3 {
        let size = vec2(image.width as f32, image.height as f32);
        let minify = gradients.is_some_and(|g| g.iter().any(|d| (*d * size).length_squared() > 1.));
        let x = self.s.coordinate(uv.x, image.width);
        let y = self.t.coordinate(uv.y, image.height);
        let nearest = if minify {
            self.nearest_min
        } else {
            self.nearest_mag
        };
        if nearest {
            return image.texel(
                (x as usize).min(image.width - 1),
                (y as usize).min(image.height - 1),
            );
        }
        let (x0, x1, tx) = self.s.taps(x, image.width);
        let (y0, y1, ty) = self.t.taps(y, image.height);
        let row = |y| image.texel(x0, y).lerp(image.texel(x1, y), tx);
        row(y0).lerp(row(y1), ty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec3;

    #[test]
    fn linear_light_seams_and_independent_wrapping() {
        let image = Image {
            width: 2,
            height: 2,
            channels: 4,
            data: vec![
                255, 0, 0, 0, 0, 255, 0, 255, 0, 0, 255, 0, 128, 128, 128, 32,
            ],
        };
        let sample = |s: Sampler, x, y| s.sample(&image, vec2(x, y), None);
        let linear = Sampler::default();
        assert_eq!(sample(linear, 0.25, 0.25), Vec3::X);
        assert_eq!(sample(linear, 0.25, 0.75), Vec3::Z);
        assert!(sample(linear, 0.75, 0.75).abs_diff_eq(Vec3::splat(0.215861), 1e-6));
        assert_eq!(sample(linear, 0.5, 0.25), vec3(0.5, 0.5, 0.));
        assert_eq!(sample(linear, 1., 0.25), vec3(0.5, 0.5, 0.));
        let other = Sampler {
            s: Wrap::Mirror,
            t: Wrap::Clamp,
            ..linear
        };
        assert_eq!(sample(other, 1., 0.25), Vec3::Y);
        assert_eq!(sample(other, 1.25, -2.), Vec3::Y);
        assert_eq!(sample(other, -0.25, 1.25), Vec3::Z);
        assert_eq!(sample(linear, -0.25, 1.25), Vec3::Y);
        assert_eq!(sample(linear, 2.25, -0.25), Vec3::Z);
    }

    #[test]
    fn nearest_and_linear_mipmap_fallbacks_select_by_footprint() {
        let image = Image {
            width: 2,
            height: 1,
            channels: 1,
            data: vec![0, 255],
        };
        for mode in [9728, 9729, 9984, 9985, 9986, 9987] {
            let nearest = matches!(mode, 9728 | 9984 | 9986);
            let s = SamplerDef {
                min_filter: Some(mode),
                mag_filter: Some(if nearest { 9729 } else { 9728 }),
                ..SamplerDef::default()
            }
            .read()
            .unwrap();
            let at = |step| {
                s.sample(&image, vec2(0.375, 0.), Some([Vec2::X * step, Vec2::ZERO]))
                    .x
            };
            assert_eq!(at(0.1), if nearest { 0.25 } else { 0. });
            assert_eq!(at(0.8), if nearest { 0. } else { 0.25 });
        }
    }
}
