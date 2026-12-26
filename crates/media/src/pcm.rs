use std::io::{self, Write};

pub(crate) const RATE: u32 = 48_000;

/// The nearest sample (or GIF tick) to a boundary. Rounding each frame's
/// duration separately would drift whenever the two clocks don't divide.
pub(crate) fn boundary(frame: u32, rate: u32, fps: u32) -> u64 {
    (u64::from(frame) * u64::from(rate) + u64::from(fps / 2)) / u64::from(fps)
}

fn integer(value: f32, peak: f32) -> i32 {
    // Float-to-int conversion maps NaN to zero. Saturate the positive
    // endpoint, which is one unit below the absolute negative endpoint.
    (value * peak).round().clamp(-peak, peak - 1.0) as i32
}

pub(crate) fn write_pcm<const BYTES: usize>(
    mut out: impl Write,
    samples: &[[f32; 2]],
) -> io::Result<()> {
    let mut block = [0_u8; 12_288];
    let peak = (1_u32 << (8 * BYTES - 1)) as f32;
    for input in samples.chunks(block.len() / (2 * BYTES)) {
        let mut n = 0;
        for &value in input.iter().flatten() {
            let bytes = integer(value, peak).to_le_bytes();
            block[n..n + BYTES].copy_from_slice(&bytes[..BYTES]);
            n += BYTES;
        }
        out.write_all(&block[..n])?;
    }
    Ok(())
}

pub(crate) fn wave(mut out: impl Write, samples: &[[f32; 2]]) -> io::Result<()> {
    let bytes = u32::try_from(samples.len())
        .ok()
        .and_then(|len| len.checked_mul(6))
        .filter(|len| *len <= u32::MAX - 36)
        .ok_or_else(|| io::Error::other("WAV exceeds the RIFF 4 GiB size limit"))?;
    out.write_all(b"RIFF")?;
    out.write_all(&(bytes + 36).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16_u32.to_le_bytes())?;
    out.write_all(&1_u16.to_le_bytes())?; // PCM
    out.write_all(&2_u16.to_le_bytes())?;
    out.write_all(&RATE.to_le_bytes())?;
    out.write_all(&(RATE * 6).to_le_bytes())?;
    out.write_all(&6_u16.to_le_bytes())?;
    out.write_all(&24_u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&bytes.to_le_bytes())?;
    write_pcm::<3>(out, samples)
}
