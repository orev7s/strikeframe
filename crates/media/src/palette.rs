//! Preserve alpha coverage and background disposal across GIF palette changes.

// A fixed 4x4 ordered dither keeps soft edges and fades visible without
// random noise changing between frames.
pub(crate) fn frame(w: u32, h: u32, rgba: &[u8]) -> gif::Frame<'static> {
    const THRESHOLD: [[u8; 4]; 4] = [
        [8, 136, 40, 168],
        [200, 72, 232, 104],
        [56, 184, 24, 152],
        [248, 120, 216, 88],
    ];
    let mut pixels = rgba.to_vec();
    for (y, row) in pixels.chunks_mut(w as usize * 4).enumerate() {
        for (x, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if p[3] > THRESHOLD[y % 4][x % 4] {
                p[3] = 255;
            } else {
                p.fill(0);
            }
        }
    }
    let mut frame = gif::Frame::from_rgba_speed(w as u16, h as u16, &mut pixels, 10);
    frame.dispose = gif::DisposalMethod::Background;
    // A fully opaque frame still needs a transparent background on disposal.
    // Otherwise decoders can leave its colors behind on the next frame.
    if frame.transparent.is_none()
        && let Some(palette) = &mut frame.palette
    {
        let slot = if palette.len() < 256 * 3 {
            let slot = palette.len() / 3;
            palette.extend([0; 3]);
            slot
        } else {
            let slot = reclaim(palette, frame.buffer.to_mut());
            palette[3 * slot..3 * slot + 3].fill(0);
            slot
        };
        frame.transparent = Some(slot as u8);
    }
    frame
}

// Reclaim the least-used entry by redirecting its pixels to the nearest
// remaining RGB value. Called only for a full 256-color local palette.
fn reclaim(palette: &[u8], indices: &mut [u8]) -> usize {
    let mut uses = [0u32; 256];
    for &index in indices.iter() {
        uses[index as usize] += 1;
    }
    let slot = (0..256).min_by_key(|&i| uses[i]).unwrap();
    if uses[slot] != 0 {
        let colors = palette.as_chunks::<3>().0;
        let nearest = (0..256)
            .filter(|&i| i != slot)
            .min_by_key(|&i| {
                (0..3)
                    .map(|c| {
                        let d = i32::from(colors[slot][c]) - i32::from(colors[i][c]);
                        d * d
                    })
                    .sum::<i32>()
            })
            .unwrap();
        for index in indices {
            if *index == slot as u8 {
                *index = nearest as u8;
            }
        }
    }
    slot
}
