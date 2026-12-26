use std::{
    fs::{self, File},
    io::BufReader,
    path::Path,
};
use strike_media::{Movie, png, wav};
use tempfile::tempdir;

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn locate(data: &[u8], id: &[u8; 4]) -> usize {
    data.windows(4).position(|w| w == id).unwrap()
}

fn encode(path: &Path, fps: u32, count: u32, audio: &[[f32; 2]]) {
    let mut movie = Movie::new(path, 17, 9, fps, count, audio).unwrap();
    for i in 0..count {
        movie
            .push(&[i as u8, 123, 210, 171].repeat(17 * 9))
            .unwrap();
    }
    movie.finish().unwrap();
}

#[test]
fn bad_inputs_and_aborts_leave_destination_alone() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("clip.avi");
    fs::write(&path, b"previous").unwrap();
    let open = || Movie::new(&path, 1, 1, 23, 1, &[]).unwrap();
    drop(open());
    assert!(open().finish().is_err());
    assert!(open().push(&[1, 2, 3]).is_err());
    let mut long = open();
    long.push(&[0; 4]).unwrap();
    assert!(long.push(&[0; 4]).is_err());
    assert!(long.finish().is_err());
    assert!(png(&path, 1, 1, &[]).is_err());
    assert!(png(&path, u32::MAX, u32::MAX, &[]).is_err());
    assert!(wav(dir.path(), &[]).is_err());
    for (ext, w, h, fps, len) in [
        ("avi", 0, 1, 1, 1),
        ("avi", 1, 0, 1, 1),
        ("avi", 1, 1, 0, 1),
        ("avi", 1, 1, 1, 0),
        ("avi", 1, 1, 1, u32::MAX),
        ("avi", 32768, 1, 1, 1),
        ("apng", 1, 1, 65536, 1),
        ("gif", 65536, 1, 1, 1),
        ("gif", 1, 1, 101, 1),
        ("bad", 1, 1, 1, 1),
    ] {
        assert!(Movie::new(&path.with_extension(ext), w, h, fps, len, &[]).is_err());
    }
    assert_eq!(fs::read(&path).unwrap(), b"previous");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    encode(&path, 24, 1, &[]);
    assert!(fs::read(path).unwrap().starts_with(b"RIFF"));
}

#[test]
fn wave_is_interleaved_clamped_signed_pcm24() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("pulse.wav");
    wav(&path, &[[-1.0, 1.0], [0.5, -0.5], [f32::NAN, 2.0]]).unwrap();
    let data = fs::read(&path).unwrap();
    assert_eq!(&data[..4], b"RIFF");
    assert_eq!(u32_at(&data, 4), 54);
    assert_eq!(&data[8..16], b"WAVEfmt ");
    assert_eq!(u32_at(&data, 20), 1 + (2 << 16));
    assert_eq!(u32_at(&data, 24), 48000);
    assert_eq!(u32_at(&data, 28), 288000);
    assert_eq!(u32_at(&data, 32), 6 + (24 << 16));
    assert_eq!(&data[36..40], b"data");
    assert_eq!(u32_at(&data, 40), 18);
    assert_eq!(
        &data[44..],
        &[
            0, 0, 128, 255, 255, 127, 0, 0, 64, 0, 0, 192, 0, 0, 0, 255, 255, 127
        ]
    );
    wav(&path, &[]).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().len(), 44);
}

#[test]
fn buffered_png_matches_file_output_and_propagates_flush_errors() {
    use std::io::{BufWriter, Write};
    let dir = tempdir().unwrap();
    let path = dir.path().join("image.png");
    let pixels = [4, 5, 6, 0, 240, 167, 98, 84];
    png(&path, 2, 1, &pixels).unwrap();
    let mut buf = BufWriter::new(Vec::new());
    strike_media::write_png(&mut buf, 2, 1, &pixels).unwrap();
    assert_eq!(*buf.get_ref(), fs::read(path).unwrap());
    assert!(strike_media::write_png(&mut buf, 2, 1, &[]).is_err());

    struct BadFlush;
    impl Write for BadFlush {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::other("test flush failure"))
        }
    }
    let err = strike_media::write_png(BadFlush, 2, 1, &pixels).unwrap_err();
    assert!(err.contains("test flush failure"), "{err}");
}

#[test]
fn png_and_apng_preserve_unassociated_color_and_exact_delays() {
    let dir = tempdir().unwrap();
    let frames = [[12, 34, 56, 255], [4, 5, 6, 0], [240, 167, 98, 84]];
    for ext in ["png", "APNG"] {
        let path = dir.path().join(format!("pixels.{ext}"));
        if ext == "png" {
            png(&path, 1, 1, &frames[1]).unwrap();
        } else {
            let mut movie = Movie::new(&path, 1, 1, 237, 3, &[]).unwrap();
            for frame in &frames {
                movie.push(frame).unwrap();
            }
            movie.finish().unwrap();
        }
        let mut input = png::Decoder::new(BufReader::new(File::open(path).unwrap()))
            .read_info()
            .unwrap();
        let mut pixel = [0; 4];
        if ext == "png" {
            input.next_frame(&mut pixel).unwrap();
            assert_eq!(pixel, frames[1]);
        } else {
            let animation = input.info().animation_control.unwrap();
            assert_eq!((animation.num_frames, animation.num_plays), (3, 0));
            for frame in &frames {
                input.next_frame(&mut pixel).unwrap();
                let timing = input.info().frame_control.unwrap();
                assert_eq!((timing.delay_num, timing.delay_den), (1, 237));
                assert_eq!(timing.blend_op, png::BlendOp::Source);
                assert_eq!(&pixel, frame);
            }
        }
    }
}

#[test]
fn gif_uses_cumulative_centiseconds_and_ordered_alpha() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("timing.gif");
    let mut movie = Movie::new(&path, 4, 4, 59, 118, &[]).unwrap();
    let tile = [230, 110, 90, 128].repeat(16);
    for _ in 0..118 {
        movie.push(&tile).unwrap();
    }
    movie.finish().unwrap();
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut reader = options.read_info(File::open(&path).unwrap()).unwrap();
    let mut time = 0;
    for i in 1..=118 {
        let frame = reader.read_next_frame().unwrap().unwrap();
        assert_eq!(frame.dispose, gif::DisposalMethod::Background);
        assert_eq!(
            frame
                .buffer
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] != 0)
                .count(),
            8
        );
        time += u32::from(frame.delay);
        assert_eq!(time, (i * 100 + 29) / 59);
    }
    assert_eq!(reader.repeat(), gif::Repeat::Infinite);
    assert!(reader.read_next_frame().unwrap().is_none());
    assert_eq!(time, 200);
}

#[test]
fn avi_offsets_match_padded_packets_and_audio_boundaries() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("odd-size.AVI");
    for fps in [7, 29, 59, 120, 1001] {
        let frames = 13;
        encode(&path, fps, frames, &[[0.5, -0.5]]);
        let file = fs::read(&path).unwrap();
        let data = &file[..];
        assert_eq!(u32_at(data, 4) as usize + 8, data.len());
        let video = locate(data, b"vids");
        let audio = locate(data, b"auds");
        let movi = locate(data, b"movi");
        let index = movi + u32_at(data, movi - 4) as usize;
        assert_eq!(&data[index..index + 4], b"idx1");
        assert_eq!(u32_at(data, index + 4), frames * 32);
        assert_eq!(index + 8 + frames as usize * 32, data.len());
        assert_eq!(u32_at(data, video + 20), 1);
        assert_eq!(u32_at(data, video + 24), fps);
        assert_eq!(u32_at(data, video + 32), frames);
        let at = |i: u32| (i * 48_000 + fps / 2) / fps;
        assert_eq!(u32_at(data, audio + 32), at(frames));
        let mut pos = movi + 4;
        for i in 0..frames {
            for (kind, id) in [b"00dc", b"01wb"].into_iter().enumerate() {
                let entry = index + 8 + i as usize * 32 + kind * 16;
                assert_eq!(&data[entry..entry + 4], id);
                assert_eq!(u32_at(data, entry + 8) as usize, pos - movi);
                assert_eq!(&data[pos..pos + 4], id);
                let size = u32_at(data, pos + 4);
                assert_eq!(size, u32_at(data, entry + 12));
                let packet = &data[pos + 8..pos + 8 + size as usize];
                if kind == 0 {
                    assert!(packet.starts_with(&[255, 216]));
                    assert!(packet.ends_with(&[255, 217]));
                } else {
                    assert_eq!(size, 4 * (at(i + 1) - at(i)));
                    if i == 0 {
                        assert_eq!(&packet[..4], &[0, 64, 0, 192]);
                        assert!(packet[4..].iter().all(|v| *v == 0));
                    } else {
                        assert!(packet.iter().all(|v| *v == 0));
                    }
                }
                pos += 8 + size.next_multiple_of(2) as usize;
            }
        }
        assert_eq!(pos, index);
    }
}

#[test]
fn avi_trims_excess_samples_and_omits_empty_track() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("short.avi");
    encode(&path, 60, 1, &[[1.0, -1.0]; 1000]);
    let file = fs::read(&path).unwrap();
    assert_eq!(u32_at(&file, locate(&file, b"auds") + 32), 800);
    assert_eq!(u32_at(&file, locate(&file, b"01wb") + 4), 3200);
    encode(&path, 60, 1, &[]);
    let file = fs::read(&path).unwrap();
    assert!(file.windows(4).all(|w| w != b"auds" && w != b"01wb"));
    assert_eq!(u32_at(&file, locate(&file, b"idx1") + 4), 16);
}

#[test]
#[ignore = "requires FFmpeg with libx264, libvpx-vp9, libopus, AAC and PNG"]
fn optional_formats_accept_odd_dimensions_and_short_audio() {
    let dir = tempdir().unwrap();
    for ext in ["mp4", "mov", "webm"] {
        let path = dir.path().join(format!("-some file.{ext}"));
        encode(&path, 23, 7, &[[0.5, 0.5]; 512]);
        assert!(fs::metadata(&path).unwrap().len() > 100);
        encode(&path, 31, 2, &[]);
        assert!(fs::metadata(path).unwrap().len() > 100);
    }
}

#[test]
fn opaque_gif_frames_reserve_a_transparent_background() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("fade.gif");
    let mut movie = Movie::new(&path, 16, 16, 25, 4, &[]).unwrap();
    let mut palette = Vec::new();
    for i in 0..=255 {
        palette.extend([i, 200, 10, 255]);
    }
    for opaque in [&[255; 1024][..], &palette] {
        movie.push(opaque).unwrap();
        movie.push(&[0; 1024]).unwrap();
    }
    movie.finish().unwrap();
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut reader = options.read_info(File::open(path).unwrap()).unwrap();
    for alpha in [255, 0, 255, 0] {
        let frame = reader.read_next_frame().unwrap().unwrap();
        assert!(frame.transparent.is_some());
        assert!(
            frame
                .buffer
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == alpha)
        );
    }
}
