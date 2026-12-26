use super::*;
use clap::CommandFactory;
use std::{fs, path::PathBuf};
use strikeframe::scene::{Document, Scene, VISUALS};

fn sandbox() -> output::Staging {
    output::Staging::new(&std::env::temp_dir().join("strikeframe-tests")).unwrap()
}

fn fixture(dir: &Path) -> PathBuf {
    let shot = dir.join("take 1.fx");
    fs::write(&shot,"scene Test dur=115ms size=72x48 fps=30\nmark hit 1f\nflash glint at=hit dur=40ms // cut\nsfx knock impact at=hit dur=50ms\n").unwrap();
    shot
}

fn invoke(args: &[&str]) -> Result<Value> {
    let cli = Cli::try_parse_from(std::iter::once("fx").chain(args.iter().copied()))
        .map_err(|e| e.to_string())?;
    dispatch(cli.command)
}

#[test]
fn embedded_start_and_discovery_are_executable() {
    Cli::command().debug_assert();
    let dir = sandbox();
    let input = dir.path().join("demo.fx");
    let path = input.to_str().unwrap();
    invoke(&["new", "strike", "-o", path]).unwrap();
    assert_eq!(
        fs::read_to_string(&input).unwrap(),
        include_str!("../../examples/strike.fx")
    );
    let check = invoke(&["check", path]).unwrap();
    assert_eq!(check["marks"]["hit"], 0.5);
    assert!(invoke(&["new", "strike", "-o", path]).is_err());
    assert!(invoke(&["new", "unknown", "-o", path, "--force"]).is_err());
    for name in VISUALS
        .iter()
        .map(|v| v.0)
        .map(str::to_owned)
        .chain(strike_sound::KINDS.iter().map(|s| format!("sfx.{s}")))
    {
        let spec = invoke(&["spec", &name]).unwrap();
        let example = spec["example"].as_str().unwrap();
        let doc = Document::parse(&format!("scene Test\n{example}")).unwrap();
        Scene::compile(&doc, dir.path()).unwrap_or_else(|e| panic!("{example}: {e}"));
    }
}

#[test]
fn invalid_and_duplicate_edits_leave_source_alone() {
    let dir = sandbox();
    let shot = fixture(dir.path());
    let path = shot.to_str().unwrap();
    let original = fs::read(&shot).unwrap();
    for args in [
        vec!["patch", path, "glint.width=9", "hit.at=10s", "--in-place"],
        vec!["patch", path, "hit.at=1f", "-s", "hit.at=2f", "--in-place"],
        vec!["patch", path, "glint.width=9", "-o", path, "--force"],
        vec!["patch", path, "--in-place"],
        vec!["patch", path, "glint.width=9", "--in-place", "-o", path],
        vec!["frame", path, "-o", path, "--force"],
        vec!["check", path, "--set", "glint.wdth=2"],
    ] {
        assert!(invoke(&args).is_err(), "{args:?}");
        assert_eq!(fs::read(&shot).unwrap(), original);
    }
    invoke(&[
        "patch",
        path,
        "-s",
        "glint.width=.4",
        "hit.at=2f",
        "--in-place",
    ])
    .unwrap();
    let updated = fs::read_to_string(path).unwrap();
    assert!(updated.contains("width=.4 // cut"));
    assert!(updated.contains("mark hit 2f"));
}

#[test]
fn temporary_edits_and_time_aliases() {
    let dir = sandbox();
    let shot = fixture(dir.path());
    let path = shot.to_str().unwrap();
    let original = fs::read(&shot).unwrap();
    let edited = invoke(&["check", path, "-s", "hit.at=2f", "-s", "scene.fps=25"]).unwrap();
    assert!((edited["marks"]["hit"].as_f64().unwrap() - 0.08).abs() < 1e-6);
    let out = dir.path().join("hit.png");
    let dest = out.to_str().unwrap();
    let result = invoke(&[
        "frame",
        path,
        "-a",
        "hit+1f",
        "--samples",
        "2",
        "--transparent",
        "--reverse",
        "-o",
        dest,
    ])
    .unwrap();
    assert_eq!(&fs::read(&out).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(result["size"], json!([72, 48]));
    assert!(invoke(&["frame", path, "-o", dest]).is_err());
    assert!(invoke(&["frame", path, "-o", dest, "--force", "-a", "900ms"]).is_err());
    assert!(
        invoke(&[
            "frame",
            path,
            "-o",
            dest,
            "--force",
            "--size",
            "48x32",
            "-s",
            "scene.size=64x64"
        ])
        .is_err()
    );
    assert_eq!(fs::read(&shot).unwrap(), original);
}

#[test]
fn warm_edits_are_transactional_and_recoverable() {
    let dir = sandbox();
    let input = fixture(dir.path());
    let saved = dir.path().join("a copy.fx");
    let commands = format!(
        "# hello\ncheckpoint A\nset hit.at=2f\nset hit.at=0 glint.power=-1\nshow hit\nundo\nshow hit\nredo\nshow hit\nrollback A\nwrite -o \"{}\"\nset hit.at=2f\nwrite --in-place\nquit\nundo\n",
        saved.display()
    );
    let mut out = vec![];
    session::run(&input, commands.as_bytes(), &mut out).unwrap();
    let rows: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows.len(), 13);
    assert!(rows[2].get("error").is_some());
    for (idx, mark) in [(3, "2f"), (5, "1f"), (7, "2f")] {
        assert_eq!(rows[idx]["args"]["at"], mark)
    }
    assert_eq!(rows[12]["quit"], true);
    assert!(fs::read_to_string(saved).unwrap().contains("mark hit 1f"));
    assert!(fs::read_to_string(input).unwrap().contains("mark hit 2f"));
}

#[test]
fn bundles_preserve_time_and_never_mix_with_existing_files() {
    let dir = sandbox();
    let shot = fixture(dir.path());
    let path = shot.to_str().unwrap();
    for op in ["atlas", "sequence"] {
        let out = dir.path().join(op);
        let dest = out.to_str().unwrap();
        let args = [op, path, "--wav", "--size", "48x32", "-o", dest];
        let result = invoke(&args).unwrap();
        assert_eq!(result["frames"], 4);
        let meta: Value =
            serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(meta["events"][0]["sample"], 1600);
        assert_eq!(meta["frames"].as_array().unwrap().len(), 4);
        let sum: f64 = meta["frames"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["duration_s"].as_f64().unwrap())
            .sum();
        assert!((sum - 0.115_f64).abs() < 1e-6);
        assert!(out.join("mix.wav").is_file());
        assert!(
            out.join(if op == "atlas" {
                "atlas.png"
            } else {
                "00003.png"
            })
            .is_file()
        );
        assert!(invoke(&args).is_err());
    }
}

#[test]
fn invalid_assets_and_unpublishable_stems_fail_cleanly() {
    let dir = sandbox();
    let shot = fixture(dir.path());
    let path = shot.to_str().unwrap();
    let stems = dir.path().join("stems");
    let wav = stems.join("knock.wav");
    assert!(
        invoke(&[
            "audio",
            path,
            "-o",
            wav.to_str().unwrap(),
            "--stems",
            stems.to_str().unwrap()
        ])
        .is_err()
    );
    assert!(!wav.exists());
    fs::write(&shot, "scene A\nsprite sprite1 path=missing.png").unwrap();
    assert!(
        invoke(&["check", path])
            .unwrap_err()
            .contains("missing.png")
    );
}

#[cfg(unix)]
#[test]
fn symlinks_cannot_redirect_writes_to_the_input() {
    let dir = sandbox();
    let shot = fixture(dir.path());
    let path = shot.to_str().unwrap();
    let alias = dir.path().join("alias.fx");
    std::os::unix::fs::symlink(&shot, &alias).unwrap();
    let original = fs::read(&shot).unwrap();
    assert!(
        invoke(&[
            "patch",
            path,
            "hit.at=2f",
            "-o",
            alias.to_str().unwrap(),
            "--force"
        ])
        .is_err()
    );
    assert_eq!(fs::read(shot).unwrap(), original);
}

#[test]
fn audio_can_share_a_fresh_directory_with_distinct_stem_names() {
    let dir = sandbox();
    let shot = fixture(dir.path());
    let stems = dir.path().join("tracks");
    let master = stems.join("mix.wav");
    invoke(&[
        "audio",
        shot.to_str().unwrap(),
        "-o",
        master.to_str().unwrap(),
        "--stems",
        stems.to_str().unwrap(),
    ])
    .unwrap();
    assert_eq!(&fs::read(master).unwrap()[20..22], &1u16.to_le_bytes());
    assert_eq!(
        &fs::read(stems.join("knock.wav")).unwrap()[20..22],
        &3u16.to_le_bytes()
    );
}
