//! Native reference captures and CPU timings, independent of the effect compositor.

use std::{
    error::Error,
    fs::{self, File},
    io::BufWriter,
    path::Path,
    time::Instant,
};
use strike_stage::Camera;

fn srgb(x: f32) -> u8 {
    let y = if x < 0.0031308 {
        x * 12.92
    } else {
        x.powf(1.0 / 2.4) * 1.055 - 0.055
    };
    (y * 255.).round() as u8
}

fn main() -> Result<(), Box<dyn Error>> {
    let dir = Path::new(".work/stage");
    fs::create_dir_all(dir)?;
    for (name, w, h, reverse, blocky) in [
        ("neutral", 1280, 760, false, false),
        ("reverse", 1280, 760, true, false),
        ("default", 900, 600, false, false),
        ("blocky", 900, 600, false, true),
        ("blocky-reverse", 900, 600, true, true),
        ("portrait", 450, 800, false, false),
    ] {
        let camera = Camera::new(w, h, reverse);
        let t = Instant::now();
        let stage = camera.render(blocky);
        println!("{name} {w}x{h} {:.2?}", t.elapsed());
        let file = File::create(dir.join(format!("{name}.png")))?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        let data: Vec<u8> = stage.rgb.iter().flat_map(|&c| c.map(srgb)).collect();
        writer.write_image_data(&data)?;
    }
    Ok(())
}
