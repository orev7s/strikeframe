//! A synthetic timing and alpha test, with a short noise pulse on frame 13.
use std::{env, fs, path::PathBuf};
use strike_media::{Movie, png, wav};

const W: u32 = 320;
const H: u32 = 180;
const FPS: u32 = 29;
const FRAMES: u32 = 37;
const CUE: u32 = 13;

fn boundary(frame: u32) -> usize {
    ((frame * 48_000 + FPS / 2) / FPS) as usize
}

fn pulse() -> Vec<[f32; 2]> {
    let mut samples = vec![[0.0, 0.0]; boundary(FRAMES)];
    let mut noise = 12345_u32;
    for (i, sample) in samples[boundary(CUE)..][..1536].iter_mut().enumerate() {
        noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
        let gain = (-0.0035 * i as f32).exp();
        let signal = if i == 0 {
            0.9
        } else {
            noise as i32 as f32 * (0.65 / i32::MAX as f32)
        };
        *sample = [gain * signal, -0.65 * gain * signal];
    }
    samples
}

fn chart(frame: u32) -> Vec<u8> {
    let mut rgba = vec![0; (W * H * 4) as usize];
    let dt = frame as f32 - CUE as f32;
    let cx = 160.0 + 5.0 * dt;
    let cy = 99.0 + 19.0 * (dt * 0.18).sin();
    let swatches = [
        [250, 52, 54, 255],
        [58, 246, 115, 255],
        [70, 107, 255, 255],
        [255, 255, 255, 255],
        [255, 255, 255, 128],
        [255, 255, 255, 64],
    ];
    for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = index as u32 % W;
        let y = index as u32 / W;
        if (12..24).contains(&y) && (12..108).contains(&x) && (x - 12) % 16 < 12 {
            *pixel = swatches[((x - 12) / 16) as usize];
            continue;
        }
        let r = (x as f32 - cx).hypot(y as f32 - cy);
        if r < 24.5 {
            let alpha = (255.0 * (24.5 - r)).min(255.0) as u8;
            *pixel = match frame.cmp(&CUE) {
                std::cmp::Ordering::Less => [70, 222, 255, alpha],
                std::cmp::Ordering::Equal => [255, 255, 255, alpha],
                std::cmp::Ordering::Greater => [255, 148, 48, alpha],
            };
        } else if (0.0..10.0).contains(&dt) {
            let d = ((x as f32 - 160.0).hypot(y as f32 - 99.0) - (32.0 + 4.0 * dt)).abs();
            let alpha = (255.0 * (1.0 - dt / 10.0) * (3.0 - d).clamp(0.0, 1.0)) as u8;
            if alpha > 0 {
                *pixel = [255, 217, 113, alpha];
            }
        }
    }
    rgba
}

fn main() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let dir = PathBuf::from(args.next().ok_or("usage: validate OUTPUT_DIR [--ffmpeg]")?);
    fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let audio = pulse();
    wav(&dir.join("pulse.wav"), &audio)?;
    png(&dir.join("cue.png"), W, H, &chart(CUE))?;
    let mut extensions = vec!["avi", "gif", "apng"];
    if args.any(|a| a == "--ffmpeg") {
        extensions.extend(["mp4", "webm", "mov"]);
    }
    for ext in extensions {
        let path = dir.join(format!("motion.{ext}"));
        let mut movie = Movie::new(&path, W, H, FPS, FRAMES, &audio)?;
        for frame in 0..FRAMES {
            movie.push(&chart(frame))?;
        }
        movie.finish()?;
        println!("{}", path.display());
    }
    Ok(())
}
