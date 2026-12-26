//! Render a binary PPM to stdout. Rows are smoke, fire and ink on black.
use std::{
    io::{self, Write},
    time::Instant,
};
use strike_flow::{Config, Flow, Mode};

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let n: usize = args.next().and_then(|v| v.parse().ok()).unwrap_or(192);
    let seed = args.next().and_then(|v| v.parse().ok()).unwrap_or(27);
    let wind = args.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let turbulence = args.next().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let mut times: Vec<f32> = args
        .map(|arg| arg.parse().expect("expected a normalized frame time"))
        .collect();
    if times.is_empty() {
        times.extend([0.0, 0.045, 0.15, 0.30, 0.5, 0.68, 0.79, 0.91, 1.0]);
    }
    let width = times.len() * n;
    let mut out = io::BufWriter::new(io::stdout().lock());
    write!(out, "P6\n{width} {}\n255\n", 3 * n)?;
    let mut row = vec![[0u8; 3]; width * n];
    for mode in [Mode::Smoke, Mode::Fire, Mode::Ink] {
        let start = Instant::now();
        let mut flow = Flow::new(Config {
            mode,
            resolution: n,
            seed,
            wind,
            turbulence,
            duration: 1.8,
        });
        for (frame, t) in times.iter().copied().enumerate() {
            for (i, &[r, g, b, alpha]) in flow.seek(1.8 * t).iter().enumerate() {
                row[i / n * width + frame * n + i % n] = [r, g, b].map(|x| {
                    let light = x * alpha;
                    // A soft shoulder for emissive highlights and a display gamma.
                    (255.0 * (light / (0.85 + light)).powf(1.0 / 2.2)).round() as u8
                });
            }
        }
        eprintln!("{mode:?} {n}² {:?}", start.elapsed());
        for pixel in &row {
            out.write_all(pixel)?;
        }
    }
    out.flush()
}
