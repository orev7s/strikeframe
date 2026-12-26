//! Placement and discovery use the standalone binary, without assets or a display.
use serde_json::{Value, json};
use std::process::Command;
use strike_stage::Camera;

fn query(args: &[&str], success: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_fx"))
        .env_clear()
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{args:?}: {out:?}");
    if success {
        assert!(out.stderr.is_empty());
        serde_json::from_slice(&out.stdout).unwrap()
    } else {
        assert!(out.stdout.is_empty());
        let diagnostic: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert!(diagnostic["error"].is_string());
        diagnostic
    }
}

fn close(v: &Value, expected: f32) {
    assert!(
        (v.as_f64().unwrap() as f32 - expected).abs() < 0.001,
        "{v} vs {expected}"
    );
}

#[test]
fn both_views_match_the_rendered_stage_and_floor_pixel_centers() {
    for (w, h) in [(256, 144), (96, 211)] {
        for reverse in [false, true] {
            let size = format!("{w}x{h}");
            let run = |points: &[&str]| {
                let mut args = vec!["project"];
                args.extend_from_slice(points);
                args.extend(["--size", &size]);
                if reverse {
                    args.push("--reverse");
                }
                query(&args, true)
            };
            let stage = Camera::new(w, h, reverse).render(false);
            let (x, y) = (w / 4, h - 7);
            let i = (y * w + x) as usize;
            assert_eq!(stage.object[i], 0);
            let uv = format!(
                "{},{}",
                (x as f32 + 0.5) / w as f32,
                (y as f32 + 0.5) / h as f32
            );
            let back = run(&[&uv, "--y", "0"]);
            let floor = &back["points"][0];
            for (n, value) in stage.world[i].iter().enumerate() {
                close(&floor["world"][n], *value);
            }
            close(&floor["depth"], stage.depth[i]);
            let result = run(&[
                "target",
                "actor",
                "-.78,3.1,.25",
                floor["pos"].as_str().unwrap(),
            ]);
            assert_eq!(result["size"], json!([w, h]));
            assert_eq!(result["reverse"], reverse);
            let p = &result["points"];
            for (n, id) in [(0, 2), (1, 1)] {
                let px = |axis: usize| p[n]["px"][axis].as_f64().unwrap() as usize;
                let index = px(1) * w as usize + px(0);
                assert_eq!(stage.object[index], id);
                assert!(stage.depth[index] < p[n]["depth"].as_f64().unwrap() as f32);
                assert_eq!(p[n]["in_frame"], true);
            }
            assert_eq!(p[2]["world"], json!([-0.78, 3.1, 0.25]));
            close(&p[3]["px"][0], x as f32 + 0.5);
            close(&p[3]["px"][1], y as f32 + 0.5);
            close(&p[3]["uv"][1], (y as f32 + 0.5) / h as f32);
        }
    }
}

#[test]
fn bounds_behind_the_eye_and_bad_requests_are_unambiguous() {
    let result = query(&["project", "-123,123,123", "100,1,0", "center"], true);
    let p = &result["points"];
    assert!(p[0]["depth"].as_f64().unwrap() < 0.);
    assert!(p[0]["px"].is_null() && p[0]["uv"].is_null());
    assert_eq!(p[0]["in_frame"], false);
    assert_eq!(p[1]["in_frame"], false);
    assert!(p[1]["uv"][0].as_f64().unwrap() > 1.);
    assert_eq!(p[2]["name"], "center");
    let inverse = query(&["project", "0,0", "1,1", "--reverse", "--y", "-.5"], true);
    assert_eq!(inverse["points"][0]["in_frame"], true);
    assert_eq!(inverse["points"][1]["in_frame"], false);
    assert_eq!(inverse["points"][1]["world"][1], -0.5);
    for args in [
        &["project"][..],
        &["project", "NaN,1,2"],
        &["project", "-129,0,0"],
        &["project", "target", "typo"],
        &["project", "target", "--size", "4096x4096"],
        &["project", "0.6,1.2", "--y", "0"],
        &["project", ".5,.5", "--y", "128"],
        &["project", ".5,.5", "--y", "NaN"],
    ] {
        query(args, false);
    }
}

#[test]
fn bad_spec_keeps_answers_before_and_after_the_error_in_stderr() {
    let keys = "field.mask,field.opacity,sparks.drag,sparks.gravity,flash.width";
    let tail = "halo.bias,light.bias";
    let mixed = query(&["spec", &format!("{keys},ring.angle,{tail}")], false);
    let single = query(&["spec", "ring.angle"], false);
    assert_eq!(mixed["error"], single["error"]);
    assert!(single.get("partial").is_none());
    assert_eq!(mixed["partial"], query(&["spec", keys, tail], true));
    let more = query(
        &["spec", "slash.wdth,scene.fps,,ring.angle,ring.angle"],
        false,
    );
    assert!(more["error"].as_str().unwrap().contains("slash.width"));
    assert_eq!(more["errors"].as_array().unwrap().len(), 3);
    assert_eq!(more["partial"], query(&["spec", "scene.fps"], true));
}
