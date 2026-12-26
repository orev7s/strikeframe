//! Single-part scanline OpenEXR 2, 32-bit float RGBA, lossless ZIP.
//! https://openexr.com/en/latest/OpenEXRFileLayout.html
use flate2::{Compression, write::ZlibEncoder};
use glam::Vec4;
use rayon::prelude::*;
use std::io::{self, Seek, SeekFrom, Write};

const ROWS: usize = 16; // OpenEXR ZIP, not ZIPS

fn header(w: u32, h: u32) -> Vec<u8> {
    let mut out = 20000630_u32.to_le_bytes().to_vec();
    out.extend(2_u32.to_le_bytes());
    let mut attr = |name: &str, kind: &str, data: &[u8]| {
        out.extend(name.bytes().chain([0]));
        out.extend(kind.bytes().chain([0]));
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    };
    // Channel data within each row follows lexicographic name order.
    let mut channels = Vec::new();
    for &name in b"ABGR" {
        channels.extend([name, 0]);
        channels.extend(2_u32.to_le_bytes()); // FLOAT
        channels.extend([0; 4]); // pLinear and reserved
        channels.extend(1_u32.to_le_bytes());
        channels.extend(1_u32.to_le_bytes());
    }
    channels.push(0);
    attr("channels", "chlist", &channels);
    attr("compression", "compression", &[3]);
    let window = [0, 0, w - 1, h - 1].map(u32::to_le_bytes);
    attr("dataWindow", "box2i", window.as_flattened());
    attr("displayWindow", "box2i", window.as_flattened());
    attr("lineOrder", "lineOrder", &[0]);
    attr("pixelAspectRatio", "float", &1_f32.to_le_bytes());
    attr("screenWindowCenter", "v2f", &[0; 8]);
    attr("screenWindowWidth", "float", &1_f32.to_le_bytes());
    let rec709 = [0.64, 0.33, 0.30, 0.60, 0.15, 0.06, 0.3127, 0.3290].map(f32::to_le_bytes);
    attr("chromaticities", "chromaticities", rec709.as_flattened());
    out.push(0);
    out
}

fn block(pixels: &[Vec4], width: usize) -> io::Result<Vec<u8>> {
    let mut raw = Vec::with_capacity(pixels.len() * 16);
    for row in pixels.chunks_exact(width) {
        for c in (0..4).rev() {
            for p in row {
                raw.extend(p[c].to_le_bytes());
            }
        }
    }
    // ZIP first gathers alternating bytes, then predicts each byte from
    // its predecessor with a bias of 128. Keep the original for raw blocks.
    let mut filtered = Vec::<u8>::with_capacity(raw.len());
    filtered.extend(raw.iter().step_by(2));
    filtered.extend(raw.iter().skip(1).step_by(2));
    let mut prev = filtered[0];
    for b in &mut filtered[1..] {
        let value = *b;
        *b = value.wrapping_sub(prev).wrapping_add(128);
        prev = value;
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&filtered)?;
    let packed = encoder.finish()?;
    Ok(if packed.len() < raw.len() {
        packed
    } else {
        raw
    })
}

pub(super) fn write(
    file: &mut (impl Write + Seek),
    (w, h): (u32, u32),
    pixels: &[Vec4],
) -> io::Result<()> {
    debug_assert_eq!(pixels.len(), (w * h) as usize);
    let header = header(w, h);
    file.write_all(&header)?;
    let mut offsets = vec![[0; 8]; (h as usize).div_ceil(ROWS)];
    file.write_all(offsets.as_flattened())?;
    let mut cursor = (header.len() + offsets.len() * 8) as u64;
    // At most eight 16-row blocks in flight, regardless of thread count or
    // height. Write in order so output bytes don't depend on scheduling.
    let stride = w as usize * ROWS;
    let mut index = 0;
    for batch in pixels.chunks(stride * 8) {
        let blocks = batch
            .par_chunks(stride)
            .map(|p| block(p, w as usize))
            .collect::<io::Result<Vec<_>>>()?;
        for data in blocks {
            offsets[index] = cursor.to_le_bytes();
            file.write_all(&((index * ROWS) as u32).to_le_bytes())?;
            file.write_all(&(data.len() as u32).to_le_bytes())?;
            file.write_all(&data)?;
            cursor += 8 + data.len() as u64;
            index += 1;
        }
    }
    file.seek(SeekFrom::Start(header.len() as u64))?;
    file.write_all(offsets.as_flattened())?;
    file.flush()
}

#[test]
fn incompressible_final_row_uses_original_channel_bytes() {
    let mut state = 52_341_u32;
    let mut value = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        f32::from_bits((state & 0x1fff_ffff) + 0x1f80_0000)
    };
    let pixels: Vec<_> = (0..16)
        .map(|_| Vec4::new(value(), value(), value(), value()))
        .collect();
    let raw: Vec<_> = (0..4)
        .rev()
        .flat_map(|k| pixels.iter().flat_map(move |p| p[k].to_le_bytes()))
        .collect();
    assert_eq!(block(&pixels, 16).unwrap(), raw);
}
