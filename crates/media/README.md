# strike-media

Streaming image, sound and movie output for Strikeframe. The native writers use Rust crates and run without FFmpeg. Movie extensions are case-insensitive.

## API

```rust
use std::path::Path;
use strike_media::{Movie, png, wav};

fn export(rgba: &[u8], samples: &[[f32; 2]]) -> Result<(), String> {
    png(Path::new("still.png"), 640, 360, rgba)?;
    wav(Path::new("pulse.wav"), samples)?;
    let mut movie = Movie::new(Path::new("loop.avi"), 640, 360, 29, 58, samples)?;
    for _ in 0..58 {
        movie.push(rgba)?;
    }
    movie.finish()
}
```

Supply tightly packed, top-down, straight RGBA8 pixels. Each frame must contain exactly `width * height * 4` bytes. The four integer arguments to `Movie::new` are width, height, frames per second and frame count, all positive `u32`. Each push consumes one complete frame and retains no reference to the input.

Sound consists of 48 kHz stereo `[left, right]` pairs. Values are clipped to full scale and NaNs become silence. An empty slice omits the movie soundtrack. Nonempty audio is trimmed or padded with silence to the nearest sample at the end of the movie. Audio and GIF delay boundaries are computed from the cumulative frame number to avoid rounding drift.

Create the parent directory before writing. The writer uses a temporary file in that directory and replaces the destination only upon success. Abandoning a movie, pushing invalid data, supplying too many or too few frames, or encountering an encoder error discards the new file. The public functions return errors as strings.

## Native outputs

| Output | Encoding | Limits and timing |
| --- | --- | --- |
| `png` | Lossless RGBA8 | One still image, including RGB at zero alpha |
| `wav` | Signed little-endian 24-bit stereo PCM | Classic RIFF size limit of approximately 4 GiB |
| `.avi` | Motion JPEG, quality 95, 4:4:4 on black, interleaved 16-bit stereo PCM | Seekable `idx1` index, integer frame rate, maximum dimension 32,767, classic RIFF size limit of approximately 4 GiB |
| `.apng` | Lossless full-frame RGBA8, infinite loop | Exact 1/fps delays through 65,535 fps, no sound |
| `.gif` | Indexed color, infinite loop, ordered dithering of partial transparency | 1–100 fps, maximum dimension 65,535, no sound. Delays round to centiseconds. Some viewers slow frames shorter than 20 ms. |

AVI keeps frame buffers in memory and spools long soundtracks and indexes to the system temporary directory. Large exports need enough disk space for both the output and these temporary files.

## Optional FFmpeg outputs

Use a recent FFmpeg executable supporting `-fps_mode` and the codecs below. Set `FX_FFMPEG` to its path or make `ffmpeg` available on `PATH`. The writer streams raw video to the child process and stages supplied audio in a temporary PCM file. A missing executable or failed codec produces an error.

| Extension | Video | Sound |
| --- | --- | --- |
| `.mp4` | H.264 via libx264 on black. Even dimensions use 4:2:0, odd dimensions use 4:4:4 to retain the exact size. Some hardware players require 4:2:0. | AAC |
| `.webm` | VP9 with alpha via libvpx-vp9, 4:2:0, millisecond timestamps up to 1,000 fps. Playback needs a decoder with VP9 alpha support. | Opus via libopus |
| `.mov` | Lossless PNG frames with full RGBA, including transparent RGB values | 24-bit PCM |

AAC and Opus playback duration can vary by decoder padding. Choose WAV, AVI or MOV when exact PCM sample boundaries matter.

## Validation

Run these commands from the repository root. The example writes a 37-frame chart at 29 fps. A white flash and a short synthetic noise pulse start together at zero-based frame 13, sample 21,517. The 48 kHz track has 61,241 sample pairs. Pass `--ffmpeg` after the output directory to include all optional formats.

```sh
cargo test --manifest-path crates/media/Cargo.toml
cargo run --manifest-path crates/media/Cargo.toml --example validate -- out/media-test
cargo test --manifest-path crates/media/Cargo.toml -- --include-ignored
cargo run --manifest-path crates/media/Cargo.toml --example validate -- out/media-test --ffmpeg
```

The last two commands require the optional FFmpeg codecs.
