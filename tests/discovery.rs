//! Exercise the installed binary's compact catalog and the editing protocol.
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use strikeframe::scene::{COMMON, Document, Kind, Scene, VISUALS};

fn fx() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_fx"));
    cmd.env_clear();
    cmd
}

fn reply(args: &[&str], success: bool) -> Value {
    let out = fx().args(args).output().unwrap();
    assert_eq!(
        out.status.success(),
        success,
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (data, empty) = if success {
        (out.stdout, out.stderr)
    } else {
        (out.stderr, out.stdout)
    };
    assert!(empty.is_empty());
    serde_json::from_slice(&data).unwrap()
}

fn spec(path: &str) -> Value {
    reply(&["spec", path], true)
}

fn names(path: &str) -> Value {
    reply(&["spec", "-k", path], true)
}

fn words(v: &Value) -> BTreeSet<&str> {
    v.as_str().unwrap().split_whitespace().collect()
}

#[test]
fn compact_inventory_matches_visual_and_sound_parsers() {
    let mut leaves = Vec::new();
    for &(name, _, specific) in VISUALS {
        let kind = Kind::parse(name).unwrap();
        let keys = COMMON
            .split_whitespace()
            .chain(specific.split_whitespace())
            .filter(|key| kind.unused_option(key).is_none())
            .collect::<BTreeSet<_>>();
        assert_eq!(words(&names(name)[name]), keys);
        for key in keys {
            leaves.push(format!("{name}.{key}"));
        }
    }
    // Exercise every leaf, including the common controls of each kind.
    let answers = spec(&leaves.join(","));
    for leaf in leaves {
        assert!(answers[&leaf].is_string(), "{leaf}");
    }

    let cue = serde_json::to_value(strike_sound::Cue::default()).unwrap();
    let mut fields = cue
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .filter(|key| !matches!(*key, "id" | "kind" | "start" | "duration"))
        .collect::<BTreeSet<_>>();
    fields.extend(["at", "dur", "mute", "force"]);
    assert_eq!(words(&names("sfx.sample")["sfx.sample"]), fields);
    for key in ["path", "trim_start", "trim_end"] {
        fields.remove(key);
    }
    assert_eq!(words(&names("sfx.fire")["sfx.fire"]), fields);
    assert_ne!(words(&names("fire")["fire"]), fields);
}

#[test]
fn short_index_is_traversable_and_option_groups_are_real() {
    let top = fx().arg("--help").output().unwrap().stdout;
    assert!(top.len() < 2000 && String::from_utf8_lossy(&top).contains("fx spec groups"));
    assert_eq!(
        fx().args(["help", "spec"]).output().unwrap().stdout,
        fx().args(["spec", "--help"]).output().unwrap().stdout
    );
    let index = spec("groups");
    assert_eq!(index, reply(&["spec", "--keys"], true));
    assert!(index.to_string().len() < 750);
    let mut paths = Vec::new();
    for (prefixes, groups) in index.as_object().unwrap() {
        if prefixes == "use" {
            continue;
        }
        for kind in prefixes.split('|') {
            for group in words(groups) {
                paths.push(format!("{kind}.{group}"));
            }
        }
    }
    let query = paths.join(",");
    let all = spec(&query);
    let focused = names(&query);
    for path in paths {
        assert!(all.get(&path).is_some(), "{path}");
        let (kind, group) = path.split_once('.').unwrap();
        if let Some(example) = all[&path]["example"].as_str() {
            let doc = Document::parse(&format!("scene Test\n{example}")).unwrap();
            Scene::compile(&doc, Path::new(".")).unwrap();
        }
        if matches!(kind, "session" | "run" | "batch" | "time" | "curves") {
            continue;
        }
        let parent = names(kind);
        let valid = words(&parent[kind]);
        let mut keys = words(&focused[&path]);
        if kind == "light" && matches!(group, "legacy" | "spot" | "area" | "sun" | "point") {
            keys.extend(words(&focused["common"]["visual"]));
        }
        assert!(
            !keys.is_empty() && keys.is_subset(&valid),
            "{path} {keys:?}"
        );
    }
}

#[test]
fn common_keys_round_trip_without_broadening_types_or_repeating_groups() {
    let paths = [
        "ring",
        "light.spot",
        "light.sun",
        "light.legacy",
        "sfx.fire",
        "sfx.sample",
        "frame",
        "render.flags",
        "sfx.eq",
        "mesh.motion",
    ];
    let catalog = names(&paths.join(","));
    for path in paths {
        let mut found = words(&catalog[path]);
        let family = match path {
            "sfx.fire" | "sfx.sample" => "sfx",
            "frame" | "render.flags" => "flags",
            "sfx.eq" | "mesh.motion" => {
                assert_eq!(catalog[path], names(path)[path]);
                continue;
            }
            _ => "visual",
        };
        for key in words(&catalog["common"][family]) {
            assert!(found.insert(key), "duplicated {key} for {path}");
        }
        assert_eq!(found, words(&names(path)[path]), "{path}");
    }
    assert_eq!(
        words(&catalog["sfx.sample"]),
        BTreeSet::from(["path", "trim_end", "trim_start"])
    );
    for (kind, required, excluded) in [
        ("spot", "cone feather to aim_y", "angle radius bias"),
        (
            "point",
            "range size",
            "to aim_x cone feather angle radius bias",
        ),
        ("area", "to range size", "cone feather angle radius bias"),
        ("sun", "angle to aim_z", "size range falloff radius bias"),
        (
            "legacy",
            "radius bias",
            "type angle range to shadow diffuse",
        ),
    ] {
        let path = format!("light.{kind}");
        let data = names(&path);
        let list = words(&data[&path]);
        for key in required.split_whitespace() {
            assert!(list.contains(key), "{kind}.{key}");
        }
        for key in excluded.split_whitespace() {
            assert!(!list.contains(key), "{kind}.{key}");
        }
    }
}

#[test]
fn nested_commands_expose_actual_flags_and_requirements() {
    let nested = spec(
        "light.spot.size,light.area.size,sfx.eq.mid_hz,mesh.motion.rate,render.sampling.shutter",
    );
    for (path, word) in [
        ("light.area.size", "default 1."),
        ("light.spot.size", "default 0.12"),
    ] {
        assert!(nested[path].as_str().unwrap().contains(word), "{path}");
    }
    for (path, direct) in [
        ("sfx.eq.mid_hz", "sfx.mid_hz"),
        ("mesh.motion.rate", "mesh.rate"),
        ("render.sampling.shutter", "render.shutter"),
    ] {
        assert_eq!(nested[path], spec(direct)[direct]);
    }
    let flags = spec("batch.run.flags");
    assert_eq!(
        words(&names("batch.run")["batch.run"]),
        flags
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect()
    );
    let data = spec(
        "batch.run.jobs,run.manual,session.resume,render.samples,render.shutter,layers.frames,atlas.padding",
    );
    for (topic, need) in [
        ("batch.run.jobs", "1..32"),
        ("run.manual", "--delay-ms"),
        ("session.resume", "--journal"),
        ("render.samples", "default 1"),
        ("render.shutter", "default 0.55"),
        ("layers.frames", "--all-frames"),
        ("atlas.padding", "0..32"),
    ] {
        assert!(data[topic].as_str().unwrap().contains(need), "{topic}");
    }
    let bad = reply(
        &[
            "spec",
            "-k",
            "light.spot,light.sun.cone,light.spot,light.sun.cone,light.area,batch.run.nope,render.sampling",
        ],
        false,
    );
    assert_eq!(bad["errors"].as_array().unwrap().len(), 2);
    assert_eq!(
        bad["partial"],
        names("light.spot,light.area,render.sampling")
    );
}

#[test]
fn session_and_terminal_share_details_partial_errors_and_atomic_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("light.fx");
    let source = "scene Cue\nmark hit 200ms\nlight key type=spot at=hit\nsfx pop crack at=hit\n";
    fs::write(&path, source).unwrap();
    let topics = "light.cone,light.aim,sfx.dynamics,render.sampling,batch.run.jobs";
    let bad = "light.area,light.sun.cone,light.spot,batch.run.missing";
    let query = format!(
        "spec {topics}\nspec -k {bad}\nspec {topics} --keys\nset key.cone=~25,50 pop.ratio=2\nset key.cone=176 pop.ratio=3\nshow key.cone,pop.ratio\nundo\nshow key.cone\nquit\n"
    );
    let mut child = fx()
        .arg("session")
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(query.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    let rows = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[0], spec(topics));
    assert_eq!(rows[1], reply(&["spec", "-k", bad], false));
    assert_eq!(rows[2], names(topics));
    assert!(rows[4]["error"].is_string());
    assert_eq!(rows[5]["key.cone"]["spec"], rows[0]["light.cone"]);
    for unit in ["spot", "1..175", "default 50", "Linear", "smoothstep"] {
        assert!(rows[0]["light.cone"].as_str().unwrap().contains(unit));
    }
    assert_eq!(rows[5]["key.cone"]["value"], "~25,50");
    assert_eq!(rows[5]["pop.ratio"]["value"], "2");
    assert!(rows[7]["key.cone"]["value"].is_null());
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}
