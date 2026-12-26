//! Native RGBA filmstrips. Labels only touch the gutter above each image.
use std::path::Path;
use strikeframe::scene::Result;

pub type Color = [u8; 4];
pub const INK: Color = [13, 17, 24, 255];
pub const PAPER: Color = [226, 236, 245, 255];
pub const MUTED: Color = [141, 164, 183, 255];
pub const MINT: Color = [95, 226, 202, 255];
pub const GOLD: Color = [255, 190, 99, 255];

pub struct Image {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn new(w: usize, h: usize, color: Color) -> Self {
        Self {
            w,
            h,
            pixels: color.repeat(w * h),
        }
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        strike_media::png(path, self.w as u32, self.h as u32, &self.pixels)
    }
    pub fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: Color) {
        for row in y..(y + h).min(self.h) {
            for col in x..(x + w).min(self.w) {
                let offset = (row * self.w + col) * 4;
                self.pixels[offset..offset + 4].copy_from_slice(&color);
            }
        }
    }
    pub fn text(&mut self, x: usize, y: usize, s: &str, size: usize, color: Color) {
        for (i, c) in s.bytes().enumerate() {
            let y = y + usize::from(matches!(c, b'g' | b'j' | b'p' | b'q' | b'y')) * size;
            for (r, bits) in glyph(c).iter().enumerate() {
                for k in 0..5 {
                    if bits & (16 >> k) != 0 {
                        self.rect(x + (6 * i + k) * size, y + r * size, size, size, color);
                    }
                }
            }
        }
    }
}

// Five-column lettering for small, stable timestamps with no font dependencies.
fn glyph(c: u8) -> [u8; 7] {
    match c {
        b'0' => [14, 17, 19, 21, 25, 17, 14],
        b'1' => [4, 12, 4, 4, 4, 4, 14],
        b'2' => [14, 17, 1, 2, 4, 8, 31],
        b'3' => [30, 1, 1, 14, 1, 1, 30],
        b'4' => [2, 6, 10, 18, 31, 2, 2],
        b'5' => [31, 16, 16, 30, 1, 1, 30],
        b'6' => [6, 8, 16, 30, 17, 17, 14],
        b'7' => [31, 1, 2, 4, 8, 8, 8],
        b'8' => [14, 17, 17, 14, 17, 17, 14],
        b'9' => [14, 17, 17, 15, 1, 2, 12],
        b'A' => [14, 17, 17, 31, 17, 17, 17],
        b'B' => [30, 17, 17, 30, 17, 17, 30],
        b'C' => [15, 16, 16, 16, 16, 16, 15],
        b'D' => [30, 17, 17, 17, 17, 17, 30],
        b'E' => [31, 16, 16, 30, 16, 16, 31],
        b'F' => [31, 16, 16, 30, 16, 16, 16],
        b'G' => [15, 16, 16, 23, 17, 17, 15],
        b'H' => [17, 17, 17, 31, 17, 17, 17],
        b'I' => [14, 4, 4, 4, 4, 4, 14],
        b'J' => [7, 2, 2, 2, 2, 18, 12],
        b'K' => [17, 18, 20, 24, 20, 18, 17],
        b'L' => [16, 16, 16, 16, 16, 16, 31],
        b'M' => [17, 27, 21, 21, 17, 17, 17],
        b'N' => [17, 25, 25, 21, 19, 19, 17],
        b'O' => [14, 17, 17, 17, 17, 17, 14],
        b'P' => [30, 17, 17, 30, 16, 16, 16],
        b'Q' => [14, 17, 17, 17, 21, 18, 13],
        b'R' => [30, 17, 17, 30, 20, 18, 17],
        b'S' => [15, 16, 16, 14, 1, 1, 30],
        b'T' => [31, 4, 4, 4, 4, 4, 4],
        b'U' => [17, 17, 17, 17, 17, 17, 14],
        b'V' => [17, 17, 17, 17, 17, 10, 4],
        b'W' => [17, 17, 17, 21, 21, 21, 10],
        b'X' => [17, 17, 10, 4, 10, 17, 17],
        b'Y' => [17, 17, 10, 4, 4, 4, 4],
        b'Z' => [31, 1, 2, 4, 8, 16, 31],
        b'a' => [0, 0, 14, 1, 15, 17, 15],
        b'b' => [16, 16, 30, 17, 17, 17, 30],
        b'c' => [0, 0, 15, 16, 16, 16, 15],
        b'd' => [1, 1, 15, 17, 17, 17, 15],
        b'e' => [0, 0, 14, 17, 31, 16, 14],
        b'f' => [6, 9, 8, 28, 8, 8, 8],
        b'g' => [0, 15, 17, 17, 15, 1, 14],
        b'h' => [16, 16, 30, 17, 17, 17, 17],
        b'i' => [4, 0, 12, 4, 4, 4, 14],
        b'j' => [2, 0, 6, 2, 2, 18, 12],
        b'k' => [16, 16, 18, 20, 24, 20, 18],
        b'l' => [12, 4, 4, 4, 4, 4, 2],
        b'm' => [0, 0, 26, 21, 21, 21, 17],
        b'n' => [0, 0, 30, 17, 17, 17, 17],
        b'o' => [0, 0, 14, 17, 17, 17, 14],
        b'p' => [0, 30, 17, 17, 30, 16, 16],
        b'q' => [0, 15, 17, 17, 15, 1, 1],
        b'r' => [0, 0, 22, 25, 16, 16, 16],
        b's' => [0, 0, 15, 16, 14, 1, 30],
        b't' => [0, 8, 30, 8, 8, 9, 6],
        b'u' => [0, 0, 17, 17, 17, 17, 15],
        b'v' => [0, 0, 17, 17, 17, 10, 4],
        b'w' => [0, 0, 17, 17, 21, 21, 10],
        b'x' => [0, 0, 17, 10, 4, 10, 17],
        b'y' => [0, 17, 17, 17, 15, 1, 14],
        b'z' => [0, 0, 31, 2, 4, 8, 31],
        b'_' => [0, 0, 0, 0, 0, 0, 31],
        b'.' => [0, 0, 0, 0, 0, 6, 6],
        b'-' => [0, 0, 0, 31, 0, 0, 0],
        b'+' => [0, 4, 4, 31, 4, 4, 0],
        b'/' => [1, 1, 2, 4, 8, 16, 16],
        b'~' => [0, 0, 9, 21, 18, 0, 0],
        b'%' => [25, 25, 2, 4, 8, 19, 19],
        _ => [0; 7],
    }
}

const GAP: usize = 10;
const BAR: usize = 32;
pub struct Sheet {
    pub image: Image,
    source: (usize, usize),
    w: usize,
    h: usize,
    lane: usize,
    cols: usize,
    count: usize,
}

impl Sheet {
    pub fn new((w, h): (u32, u32), n: usize, pairs: bool) -> Self {
        let (w, h) = (w as usize, h as usize);
        let count = if pairs { n * 2 } else { n };
        let cols = if pairs {
            if n <= 3 || w >= h * 2 {
                2
            } else if n <= 8 {
                4
            } else {
                6
            }
        } else if n <= 3 {
            n
        } else if n == 4 {
            2
        } else {
            (n as f32).sqrt().ceil() as usize
        };
        let rows = count.div_ceil(cols);
        // Keep the common six-frame case readable and bound memory on long strips.
        let limit_x = (1400 / cols).min(680);
        let limit_y = (1650 / rows).min(490);
        let scale = (limit_x as f32 / w as f32)
            .min(limit_y as f32 / h as f32)
            .min(1.);
        let tw = ((w as f32 * scale).round() as usize).max(1);
        let th = ((h as f32 * scale).round() as usize).max(1);
        let lane = tw.max(180);
        let image = Image::new(cols * (lane + GAP) + GAP, rows * (th + BAR) + GAP, INK);
        Self {
            image,
            source: (w, h),
            w: tw,
            h: th,
            lane,
            cols,
            count,
        }
    }
    /// Reviewers may ignore PNG alpha. Composite preview cells only, leaving
    /// the native peak, detail and standalone sheet exports unmodified.
    pub fn matte(&mut self) {
        for pixel in self.image.pixels.as_chunks_mut::<4>().0 {
            let a = u16::from(pixel[3]);
            if a == 255 {
                continue;
            }
            for c in 0..3 {
                pixel[c] =
                    ((u16::from(pixel[c]) * a + u16::from(INK[c]) * (255 - a) + 127) / 255) as u8;
            }
            pixel[3] = 255;
        }
    }
    fn origin(&self, i: usize) -> (usize, usize) {
        let row = i / self.cols;
        let span = self.lane + GAP;
        let free = ((row + 1) * self.cols).saturating_sub(self.count);
        (
            GAP + (i % self.cols) * span + free * span / 2,
            row * (self.h + BAR),
        )
    }
    pub fn label(&mut self, i: usize, t: f32, side: &str, tag: &str, accent: Color) {
        let (x, y) = self.origin(i);
        let mut time = format!("{t:.6}");
        while time.len() > time.find('.').unwrap() + 4 && time.ends_with('0') {
            time.pop();
        }
        let left = format!("{side}{time} S");
        let size = if self.lane >= 228 && self.lane >= (left.len() + tag.len() + 2) * 12 {
            2
        } else {
            1
        };
        self.image.rect(x, y, self.lane, BAR, INK);
        let y = y + (BAR - 7 * size) / 2;
        self.image.text(
            x,
            y,
            &left,
            size,
            if side.is_empty() { PAPER } else { accent },
        );
        self.image
            .text(x + (left.len() + 2) * size * 6, y, tag, size, accent);
    }
    pub fn frame(&mut self, i: usize, pixels: &[u8]) {
        let (x, y) = self.origin(i);
        let (x, y) = (x + (self.lane - self.w) / 2, y + BAR);
        let (sw, sh) = self.source;
        for v in 0..self.h {
            let start = ((v + y) * self.image.w + x) * 4;
            let dst = &mut self.image.pixels[start..start + self.w * 4];
            if self.w == sw && self.h == sh {
                dst.copy_from_slice(&pixels[v * sw * 4..(v + 1) * sw * 4]);
                continue;
            }
            // Sample a box in premultiplied space so clear edges stay clean.
            for (u, pixel) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let mut sum = [0_u64; 4];
                let mut n = 0;
                for row in v * sh / self.h..(v + 1) * sh / self.h {
                    for col in u * sw / self.w..(u + 1) * sw / self.w {
                        let k = (row * sw + col) * 4;
                        let a = u64::from(pixels[k + 3]);
                        for c in 0..3 {
                            sum[c] += u64::from(pixels[k + c]) * a;
                        }
                        sum[3] += a;
                        n += 1;
                    }
                }
                for c in 0..3 {
                    pixel[c] = ((sum[c] + sum[3] / 2) / sum[3].max(1)) as u8;
                }
                pixel[3] = ((sum[3] + n / 2) / n) as u8;
            }
        }
    }
}
