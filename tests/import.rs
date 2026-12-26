//! Exercise the real binary from outside the project. Native cases mask FFmpeg.
use serde_json::{Value, json};
use std::{env, fs, path::Path, process::Command};
use strike_media::Movie;

fn fx(dir: &Path, args: &[&str], movie: bool, success: bool) -> Value {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_fx"));
    cmd.current_dir(dir)
        .args(args)
        .env("RAYON_NUM_THREADS", "2");
    if !movie {
        cmd.env("FX_FFMPEG", dir.join("missing decoder"));
    }
    let out = cmd.output().unwrap();
    assert_eq!(out.status.success(), success, "{args:?} {out:?}");
    let bytes = if success { &out.stdout } else { &out.stderr };
    assert!(if success {
        out.stderr.is_empty()
    } else {
        out.stdout.is_empty()
    });
    assert_eq!(bytes.iter().filter(|&&x| x == b'\n').count(), 1);
    serde_json::from_slice(bytes).unwrap()
}

#[test]
fn still_moves_with_scene_and_keeps_alpha_without_tools() {
    let root = tempfile::tempdir().unwrap();
    let d = root.path();
    let name = "-still ; take.PNG";
    let png = d.join(name);
    strike_media::png(&png, 32, 24, &[4, 8, 9, 111].repeat(32 * 24)).unwrap();
    let bytes = fs::read(&png).unwrap();
    fs::create_dir(d.join("empty dir")).unwrap();
    let args = [
        "import",
        "-o",
        "empty dir",
        "--dur",
        "12f",
        "--fps",
        "24",
        "--",
        name,
    ];
    let info = fx(d, &args, false, true);
    assert_eq!(info["scene"], "empty dir/scene.fx");
    assert_eq!(info["duration"], 0.5);
    assert_eq!(info["size"], json!([32, 24]));
    assert_eq!(info["audio"], false);
    assert_eq!(info["frames"], 12);
    fx(d, &args, false, false);
    assert_eq!(fs::read(&png).unwrap(), bytes);
    fs::remove_file(&png).unwrap();
    fs::rename(d.join("empty dir"), d.join("moved")).unwrap();
    fx(
        d,
        &["frame", "moved/scene.fx", "-a", "end", "-o", "proof.png"],
        false,
        true,
    );
    assert_eq!(fs::read(d.join("proof.png")).unwrap(), bytes);
    fx(
        d,
        &["import", "proof.png", "-o", "bad", "--from", "1s"],
        false,
        false,
    );
    assert!(!d.join("bad").exists());
}

#[test]
fn wav_is_cut_at_source_samples_including_both_boundaries() {
    let root = tempfile::tempdir().unwrap();
    let d = root.path();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 44100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(d.join("sample.wav"), spec).unwrap();
    for i in 0..44100 {
        writer.write_sample(i as i16).unwrap();
    }
    writer.finalize().unwrap();
    let result = fx(
        d,
        &[
            "import",
            "sample.wav",
            "-o",
            "audio",
            "--from",
            "200ms",
            "--dur",
            "9f",
            "--fps",
            "30",
        ],
        false,
        true,
    );
    assert_eq!(result["frames"], 9);
    let mut copied = hound::WavReader::open(d.join("audio/audio.wav")).unwrap();
    assert_eq!(copied.spec(), spec);
    assert!(copied.samples::<i16>().map(Result::unwrap).eq(8820..22050));
    let summary = fx(d, &["check", "audio/scene.fx", "--audio"], false, true);
    assert_eq!(summary["sounds"], 1);
    assert_eq!(summary["visuals"], 0);
    assert_eq!(summary["duration"], 0.3);
    for opts in [
        &["--from", "2s"][..],
        &["--from", "0.3", "--dur", "800ms"],
        &["--no-audio"],
        &["--dur", "0s"],
        &["--dur", "NaNs"],
    ] {
        let mut args = vec!["import", "sample.wav", "-o", "bad"];
        args.extend_from_slice(opts);
        fx(d, &args, false, false);
        assert!(!d.join("bad").exists());
    }
}

#[test]
fn bad_input_preserves_existing_files_and_removes_staging() {
    let root = tempfile::tempdir().unwrap();
    let d = root.path();
    for source in ["bad.png", "bad.wav", "list.m3u8", "bad.mp4"] {
        fs::write(d.join(source), b"#EXTM3U\nignored.mp4\n").unwrap();
    }
    fs::create_dir(d.join("folder.png")).unwrap();
    fs::File::create(d.join("huge.mp4"))
        .unwrap()
        .set_len((1 << 30) + 1)
        .unwrap();
    for source in [
        "bad.png",
        "bad.wav",
        "list.m3u8",
        "folder.png",
        "https://example.invalid/a.mp4",
        "missing.mp4",
        "huge.mp4",
        "-",
    ] {
        let result = fx(d, &["import", source, "-o", "take"], false, false);
        assert!(!result["error"].as_str().unwrap().contains("start FFmpeg"));
        assert!(!d.join("take").exists());
    }
    let error = fx(d, &["import", "bad.mp4", "-o", "take"], false, false);
    assert!(error["error"].as_str().unwrap().contains("FX_FFMPEG"));
    assert!(!d.join("take").exists());
    assert!(
        !d.read_dir().unwrap().any(|p| p
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".fx-"))
    );
}

fn decoder() -> Option<std::ffi::OsString> {
    let program = env::var_os("FX_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let out = Command::new(&program)
        .args(["-hide_banner", "-protocols"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|s| s.trim() == "fd")
        .then_some(program)
}

fn clip(d: &Path, name: &str, frames: u32, fps: u32, audio: bool) {
    let mut sound = vec![];
    if audio {
        sound.resize(24000, [0.; 2]);
        sound[7200] = [0.5, -0.25];
    }
    let mut movie = Movie::new(&d.join(name), 32, 24, fps, frames, &sound).unwrap();
    for i in 0..frames {
        movie
            .push(&[i as u8, 70, 130, 255].repeat(32 * 24))
            .unwrap();
    }
    movie.finish().unwrap();
}

#[test]
fn movie_trim_uses_one_clock_and_enforces_limits_before_publication() {
    let Some(program) = decoder() else { return };
    let root = tempfile::tempdir().unwrap();
    let d = root.path();
    let name = "clip $(touch FAKE).avi";
    clip(d, name, 10, 20, true);
    let info = fx(
        d,
        &[
            "import", name, "--from", "2f", "--dur", "6f", "-o", "my take",
        ],
        true,
        true,
    );
    assert_eq!(info["fps"], 20);
    assert_eq!(info["source"]["video_start"], 0);
    assert_eq!(info["source"]["audio_start"], 0);
    assert_eq!(info["audio"], true);
    assert_eq!(info["frames"], 6);
    assert!(!d.join("FAKE").exists());
    let mut wav = hound::WavReader::open(d.join("my take/audio.wav")).unwrap();
    assert_eq!(wav.duration(), 14400);
    let samples: Vec<_> = wav.samples::<f32>().map(Result::unwrap).collect();
    assert!(samples[..4800].iter().all(|s| *s == 0.));
    assert!((samples[4800] - 0.5).abs() < 0.0001);
    assert!((samples[4801] + 0.25).abs() < 0.0001);
    // The native AVI writer uses MJPEG. Compare with an independent seek
    // into the encoded video, including its actual chroma rounding.
    let reference = Command::new(program)
        .current_dir(d)
        .args([
            "-v",
            "error",
            "-i",
            name,
            "-ss",
            "0.1",
            "-frames:v",
            "1",
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(reference.status.success(), "{reference:?}");
    let file = fs::File::open(d.join("my take/frames/00000.png")).unwrap();
    let mut png = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; 32 * 24 * 4];
    png.next_frame(&mut pixels).unwrap();
    assert!(pixels == reference.stdout);
    let silent = fx(
        d,
        &[
            "import",
            name,
            "-o",
            "quiet",
            "--no-audio",
            "--size",
            "64x48",
            "--fps",
            "10",
        ],
        true,
        true,
    );
    assert_eq!(silent["audio"], false);
    assert_eq!(silent["size"], json!([64, 48]));
    assert_eq!(silent["frames"], 5);
    assert!(!d.join("quiet/audio.wav").exists());
    clip(d, "long.avi", 61, 1, false);
    fs::write(d.join("wrong.mp4"), b"#EXTM3U\nclip.avi\n").unwrap();
    for args in [
        &["wrong.mp4"][..],
        &["long.avi"],
        &[name, "--dur", "11f"],
        &[name, "--from", "1s"],
        &[name, "--dur", "60s", "--fps", "240"],
    ] {
        let mut cmd = vec!["import", "-o", "bad"];
        cmd.extend_from_slice(args);
        fx(d, &cmd, true, false);
        assert!(!d.join("bad").exists());
    }
    let silent = fx(
        d,
        &["import", "long.avi", "-o", "short", "--dur", "2s"],
        true,
        true,
    );
    assert_eq!(silent["audio"], false);
    assert_eq!(silent["frames"], 2);
    fs::rename(d.join("my take"), d.join("moved")).unwrap();
    fs::remove_file(d.join(name)).unwrap();
    fx(d, &["check", "moved/scene.fx", "--audio"], false, true);
}

#[test]
fn fractional_cadence_and_delayed_audio_survive_trim() {
    let Some(program) = decoder() else { return };
    let root = tempfile::tempdir().unwrap();
    let d = root.path();
    clip(d, "input.avi", 10, 20, true);
    let out = Command::new(program)
        .current_dir(d)
        .args([
            "-v",
            "error",
            "-i",
            "input.avi",
            "-itsoffset",
            "0.1",
            "-i",
            "input.avi",
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-vf",
            "fps=30000/1001",
            "-c:v",
            "png",
            "-c:a",
            "pcm_s16le",
            "delayed.mov",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let imported = fx(
        d,
        &["import", "delayed.mov", "--from", "50ms", "-o", "shot"],
        true,
        true,
    );
    assert_eq!(imported["fps"], 30);
    assert_eq!(imported["source"]["fps"], "30000/1001");
    assert_eq!(imported["source"]["audio_start"], 0.1);
    assert_eq!(imported["source"]["video_start"], 0);
    let mut wav = hound::WavReader::open(d.join("shot/audio.wav")).unwrap();
    let peak = wav
        .samples::<f32>()
        .map(Result::unwrap)
        .position(|s| s > 0.1)
        .unwrap();
    assert_eq!(peak / 2, 9600);
}

#[test]
fn late_video_holds_first_picture_without_moving_audio() {
    let Some(program) = decoder() else { return };
    let root = tempfile::tempdir().unwrap();
    let d = root.path();
    clip(d, "input.avi", 10, 20, true);
    let out = Command::new(program)
        .current_dir(d)
        .args([
            "-v",
            "error",
            "-i",
            "input.avi",
            "-itsoffset",
            "0.1",
            "-i",
            "input.avi",
            "-map",
            "1:v",
            "-map",
            "0:a",
            "-c",
            "copy",
            "delayed.mov",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let info = fx(
        d,
        &["import", "delayed.mov", "--from", "50ms", "-o", "late"],
        true,
        true,
    );
    assert_eq!(info["source"]["video_start"], 0.1);
    assert_eq!(info["source"]["audio_start"], 0);
    assert_eq!(info["frames"], 11);
    let a = fs::read(d.join("late/frames/00000.png")).unwrap();
    let b = fs::read(d.join("late/frames/00001.png")).unwrap();
    assert_eq!(a, b);
    let mut wav = hound::WavReader::open(d.join("late/audio.wav")).unwrap();
    let mut samples = wav.samples::<f32>().map(Result::unwrap);
    assert_eq!(samples.by_ref().position(|s| s > 0.1), Some(9600));
    assert!(samples.skip(1).all(|s| s == 0.0));
    assert_eq!(wav.duration(), 26400);
}

#[test]
fn rejects_invalid_float_samples_and_truncated_wav() {
    let root = tempfile::tempdir().unwrap();
    let d = root.path();
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let path = d.join("float.wav");
    let mut writer = hound::WavWriter::create(&path, spec).unwrap();
    for i in 0..9600 {
        writer
            .write_sample(if i == 9599 { f32::NAN } else { 0.0f32 })
            .unwrap();
    }
    writer.finalize().unwrap();
    fx(d, &["import", "float.wav", "-o", "bad"], false, false);
    assert!(!d.join("bad").exists());
    fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(30000)
        .unwrap();
    fx(
        d,
        &["import", "float.wav", "--dur", "20ms", "-o", "bad"],
        false,
        false,
    );
    assert!(!d.join("bad").exists());
}
