//! Read actual output independently of the renderer and the EXR writer.
use flate2::read::ZlibDecoder;
use serde_json::Value;
use std::{fs, io::Read, path::Path, process::Command};

fn fx(dir: &Path, args: &[&str], success: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_fx"))
        .current_dir(dir)
        .env("PATH", "/missing")
        .env("RAYON_NUM_THREADS", "2")
        .args(["layers", "shot.fx"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{args:?} {out:?}");
    serde_json::from_slice(if success { &out.stdout } else { &out.stderr }).unwrap()
}

// Test reader for the single-part ZIP profile. Check the actual offset table,
// including a partial final block, and undo the predictor before deinterleaving.
fn decode(path: &Path, w: usize, h: usize) -> Vec<[f32; 4]> {
    let data = fs::read(path).unwrap();
    assert_eq!(&data[..8], b"\x76\x2f\x31\x01\x02\0\0\0");
    let word = |i| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
    let mut k = 8;
    let mut channels = Vec::new();
    while data[k] != 0 {
        let name = data[k..].split(|&b| b == 0).next().unwrap();
        k += name.len() + 1;
        k += data[k..].iter().position(|&b| b == 0).unwrap() + 1;
        let len = word(k);
        k += 4;
        match name {
            b"compression" => assert_eq!(data[k], 3),
            b"dataWindow" | b"displayWindow" => assert_eq!(
                [word(k), word(k + 4), word(k + 8), word(k + 12)],
                [0, 0, w - 1, h - 1]
            ),
            b"channels" => {
                for j in (k..k + len - 1).step_by(18) {
                    channels.push(data[j]);
                    assert_eq!(word(j + 2), 2);
                }
            }
            _ => {}
        }
        k += len;
    }
    assert_eq!(&channels, b"ABGR");
    k += 1;
    let mut rgba = vec![[0.; 4]; w * h];
    let mut next = k + h.div_ceil(16) * 8;
    for y in (0..h).step_by(16) {
        let pos = u64::from_le_bytes(data[k..k + 8].try_into().unwrap()) as usize;
        k += 8;
        assert_eq!(pos, next);
        assert_eq!(word(pos), y);
        next = pos + 8 + word(pos + 4);
        let mut raw = data[pos + 8..next].to_vec();
        let size = w * 16 * (h - y).min(16);
        if raw.len() < size {
            let mut v = vec![];
            ZlibDecoder::new(raw.as_slice())
                .read_to_end(&mut v)
                .unwrap();
            assert_eq!(v.len(), size);
            for i in 1..size {
                v[i] = v[i].wrapping_add(v[i - 1]).wrapping_sub(128);
            }
            raw = v[..size / 2]
                .iter()
                .zip(&v[size / 2..])
                .flat_map(|(&a, &b)| [a, b])
                .collect();
        }
        assert_eq!(raw.len(), size);
        for (i, &value) in raw.as_chunks::<4>().0.iter().enumerate() {
            let row = y + i / (4 * w);
            rgba[row * w + i % w][3 - i / w % 4] = f32::from_le_bytes(value);
        }
    }
    assert_eq!(next, data.len());
    rgba
}

#[test]
fn real_float_planes_recompose_and_edits_do_not_mutate() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let src = "scene Shot fps=24 dur=1s\nmark hit 6f\nfield patch expr=1 color=80ff00 blend=over opacity=.5 radius=1\nfield arc expr=5 color=00f radius=2 blend=add";
    fs::write(d.join("shot.fx"), src).unwrap();
    let report = fx(
        d,
        &[
            "-o",
            "v1",
            "--size",
            "199x145",
            "--transparent",
            "--samples",
            "3",
            "--reverse",
            "-s",
            "patch.opacity=.25",
        ],
        true,
    );
    assert!(report["peak_rgb"].as_f64().unwrap() > 5.);
    let manifest: Value =
        serde_json::from_slice(&fs::read(d.join("v1/manifest.json")).unwrap()).unwrap();
    let f = &manifest["frames"][0];
    assert_eq!(f["time_s"], 0.25);
    assert_eq!(manifest["alpha"], "premultiplied");
    assert_eq!(manifest["color_space"], "Linear Rec.709");
    assert_eq!(manifest["reverse"], true);
    let pass = |key: &str| decode(&d.join("v1").join(f[key].as_str().unwrap()), 199, 145);
    let (base, glow, beauty) = (pass("base"), pass("bloom"), pass("beauty"));
    assert!(
        base.iter()
            .any(|&[r, g, b, a]| (r - 0.0539651).abs() < 1e-6 && g == 0.25 && a == 0.25 && b == 5.)
    );
    assert!(base.contains(&[0., 0., 5., 0.]));
    assert!(glow.iter().any(|v| v[2] > 0.));
    for ((a, b), c) in base.iter().zip(&glow).zip(beauty) {
        assert_eq!(b[3], 0.);
        assert_eq!(c, std::array::from_fn(|k| a[k] + b[k]));
    }
    fx(d, &["-o", "v1"], false);
    fx(d, &["-o", "bad", "-s", "patch.opacity=3"], false);
    assert!(!d.join("bad").exists());
    assert_eq!(fs::read_to_string(d.join("shot.fx")).unwrap(), src);
}

#[test]
fn sequence_range_reproduces_full_frames_and_retains_original_indices() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("shot.fx"),
        "scene Shot size=61x35 fps=24 dur=5f\nmark hit 2f\nflash burst at=hit dur=2f",
    )
    .unwrap();
    assert_eq!(fx(d, &["-o", "full", "--all-frames"], true)["frames"], 5);
    assert_eq!(
        fx(d, &["-o", "range", "--frames", "2.."], true)["frames"],
        3
    );
    assert_eq!(
        fx(d, &["-o", "picks", "-a", "0,hit,3f..4f,end"], true)["frames"],
        5
    );
    let manifest = |take: &str| -> Value {
        serde_json::from_slice(&fs::read(d.join(take).join("manifest.json")).unwrap()).unwrap()
    };
    assert_eq!(manifest("full")["blender"]["frame_offset"], -1);
    assert_eq!(
        manifest("range")["blender"],
        serde_json::json!({
            "frame_start":3, "frame_offset":1, "frame_duration":3
        })
    );
    assert!(manifest("picks").get("blender").is_none());
    for p in ["beauty", "base", "bloom"] {
        for i in 2..=4 {
            let read = |take: &str, n| fs::read(d.join(format!("{take}/{p}/{n:05}.exr"))).unwrap();
            assert_eq!(read("full", i), read("range", i));
            assert_eq!(read("full", i), read("picks", i - 1));
        }
    }
    for range in ["2..5", "4..1", "3", "1f..2f"] {
        fx(d, &["-o", "bad", "--frames", range], false);
    }
    fx(d, &["-o", "bad", "--all-frames", "-a", "hit"], false);
    assert!(!d.join("bad").exists());
}

#[test]
fn rejects_plate_and_keeps_completed_frames_on_late_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fs::write(d.join("shot.fx"),"scene Shot size=64x41 fps=24 dur=4f\nplate back path=plate.png\nsprite missing path=missing.png at=2f dur=1f").unwrap();
    let err = fx(d, &["-o", "out", "--all-frames"], false);
    assert!(err["error"].as_str().unwrap().contains("--transparent"));
    assert!(!d.join("out").exists());
    let err = fx(d, &["-o", "out", "--all-frames", "--transparent"], false);
    assert!(err["error"].as_str().unwrap().contains("frame 2"));
    assert!(!d.join("out/manifest.json").exists());
    for p in ["beauty", "base", "bloom"] {
        let dir = d.join("out").join(p);
        assert!(dir.join("00001.exr").exists());
        assert!(!dir.join("00002.exr").exists());
    }
}
