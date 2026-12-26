//! Public, scene-linear tests of the world-space shadow path.
use glam::{Vec3, Vec4};
use serde_json::json;
use std::{fs, path::Path};
use strike_stage::Camera;
use strikeframe::{
    render::{HdrRenderer, View},
    scene::{Backdrop, Document, Scene},
};

const W: u32 = 288;
const H: u32 = 192;
const TILE: &str = "v -1 0 -1\nv -1 0 1\nv 1 0 1\nv 1 0 -1\nf 1 2 3 4\n";
const ZENITH: &str = "light key type=sun pos=0,5,0 to=0,0,0 angle=0 specular=0 shadow=1 dur=2";
fn image(dir: &Path, body: &str, bg: Backdrop, reverse: bool, t: f32) -> Vec<Vec4> {
    let text = format!("scene Test size={W}x{H} dur=2 bloom=0\n{body}");
    let scene = Scene::compile(&Document::parse(&text).unwrap(), dir).unwrap();
    let view = View {
        bg,
        reverse,
        ..View::new(&scene)
    };
    HdrRenderer::new(&scene, view)
        .unwrap()
        .frame(t)
        .unwrap()
        .base
}

fn at(reverse: bool, world: [f32; 3]) -> usize {
    let [x, y, _] = Camera::new(W, H, reverse).project(world);
    (y as u32 * W + x as u32) as usize
}

#[test]
fn cast_shadows_follow_the_world_in_both_cameras_and_rigs() {
    let light = "light key type=sun pos=4,4,0 to=0,0,0 angle=0 specular=0 shadow=1";
    for reverse in [false, true] {
        for bg in [Backdrop::Stage, Backdrop::Blocky] {
            let render = |body: &str| image(Path::new("."), body, bg, reverse, 0.5);
            let neutral = render("");
            let clear = render(&light.replace("shadow=1", "shadow=0"));
            let shadow = render(light);
            let partial = render(&light.replace("shadow=1", "shadow=.4"));
            // The actor's center at y=1.18 projects along -X onto this floor point.
            let i = at(reverse, [0.52, 0., 0.]);
            assert!(clear[i].x - neutral[i].x > 0.035);
            assert_eq!(shadow[i], neutral[i]);
            assert!(partial[i].abs_diff_eq(clear[i].lerp(neutral[i], 0.4), 1e-5));
            let j = at(reverse, [0.52, 0., 1.4]);
            assert_eq!(shadow[j], clear[j]);
        }
    }
}

#[test]
fn isolated_unlit_panels_receive_independent_lights_and_exact_edge_coverage() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("tile.obj"), TILE).unwrap();
    let left = "mesh one path=tile.obj pos=-1.1,1,0 radius=.8 power=0 opacity=.5";
    let right = "mesh two path=tile.obj pos=1.1,1,0 radius=.8 power=0";
    let lights = "light warm type=point pos=-1.1,1.65,0 range=1 size=.16 shadow=1 color=f00\nlight cool type=point pos=1.1,1.65,0 range=1 size=.2 shadow=1 color=00f";
    for reverse in [false, true] {
        let render = |body: &str| image(root.path(), body, Backdrop::Clear, reverse, 0.3);
        let unlit = render(left);
        let panel = render(&format!("{left}\n{ZENITH}"));
        let mut edges = 0;
        for (p, q) in panel.iter().zip(&unlit) {
            assert_eq!(q.truncate(), Vec3::ZERO);
            assert_eq!(p.w, q.w);
            assert!(p.truncate().abs_diff_eq(Vec3::splat(p.w), 1e-5));
            edges += usize::from(p.w > 0. && p.w < 0.5);
        }
        assert!(edges > 40);
        let both = render(&format!("{left}\n{right}\n{lights}"));
        let a = both[at(reverse, [-1.1, 1., 0.])];
        let b = both[at(reverse, [1.1, 1., 0.])];
        assert!(a.x > 0.5 && a.z == 0. && a.w == 0.5);
        assert!(b.z > 1. && b.x == 0. && b.w == 1.);
        assert!(both.iter().all(|p| p.w > 0. || *p == Vec4::ZERO));
    }
}

// A single horizontal triangle on a moving GLB node. The rest bounds stay
// fixed while the node moves four local units beyond its original center.
fn moving_tile(dir: &Path) {
    let mut header = serde_json::to_vec(&json!({
        "asset":{"version":"2.0"}, "buffers":[{"byteLength":68}],
        "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":8},
            {"buffer":0,"byteOffset":44,"byteLength":24}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[-1,0,-1],"max":[1,0,1]},
            {"bufferView":1,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
            {"bufferView":2,"componentType":5126,"count":2,"type":"VEC3"}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]}],
        "materials":[{"pbrMetallicRoughness":{"metallicFactor":0.0}}],
        "nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}],"scene":0,
        "animations":[{"name":"Slide","samplers":[{"input":1,"output":2}],
            "channels":[{"sampler":0,"target":{"node":0,"path":"translation"}}]}]
    })).unwrap();
    header.resize(header.len().next_multiple_of(4), b' ');
    let data = [
        -1_f32, 0., -1., 0., 0., 1., 1., 0., -1., 0., 1., 0., 0., 0., 4., 0., 0.,
    ];
    let n = header.len() as u32;
    let mut glb = Vec::from(*b"glTF");
    glb.extend([2, 28 + n + 68, n].into_iter().flat_map(u32::to_le_bytes));
    glb.extend(b"JSON");
    glb.extend(header);
    glb.extend(68u32.to_le_bytes());
    glb.extend(b"BIN\0");
    glb.extend(data.into_iter().flat_map(f32::to_le_bytes));
    fs::write(dir.join("moving.glb"), glb).unwrap();
}

#[test]
fn posed_glb_shadows_move_between_mesh_receivers_without_camera_dependence() {
    let root = tempfile::tempdir().unwrap();
    moving_tile(root.path());
    fs::write(root.path().join("tile.obj"), TILE).unwrap();
    let tiles = "mesh left path=tile.obj pos=-1,0,0 radius=.75 power=0 dur=2\nmesh right path=tile.obj pos=1,0,0 radius=.75 power=0 dur=2";
    let moving = "mesh flag path=moving.glb pos=-1,2,0 radius=.5 clip=Slide power=0 dur=2";
    for reverse in [false, true] {
        let render = |options: &str, t| {
            image(
                root.path(),
                &format!("{tiles}\n{moving} {options}\n{ZENITH}"),
                Backdrop::Clear,
                reverse,
                t,
            )
        };
        let before = render("", 0.);
        let after = render("", 1.);
        let faded = render("opacity=.4", 1.);
        let masked = render("mask=actor", 1.);
        let left = at(reverse, [-1., 0., 0.]);
        let right = at(reverse, [1., 0., 0.]);
        assert_eq!(before[left], Vec4::W);
        assert_eq!(after[right], Vec4::W);
        assert!(before[right].x > 0.99 && after[left].x > 0.99);
        assert!((faded[right].x - 0.6).abs() < 1e-5);
        assert_eq!(masked[right], after[right]); // camera cutout only
        let tip = at(reverse, [1., 2., 0.]);
        assert!(after[tip].x > 0.99 && masked[tip].w == 0.);
        assert!(render("opacity=0", 1.)[right].x > 0.99);
    }
}

#[test]
fn offscreen_mesh_casts_onto_visible_floor_and_local_light_stops_short() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("tile.obj"), TILE).unwrap();
    let tile = "mesh screen path=tile.obj pos=0,10,0 radius=1 power=0";
    for reverse in [false, true] {
        let render = |body: &str| image(root.path(), body, Backdrop::Stage, reverse, 0.3);
        let i = at(reverse, [0., 0., 0.]);
        let neutral = render("");
        assert!(render(tile) == neutral);
        let blocked = render(&format!("{tile}\n{ZENITH}"));
        assert_eq!(blocked[i], neutral[i]);
        let local = "light lamp type=point pos=0,4,0 size=.1 shadow=1";
        let visible = render(&format!("{tile}\n{local}"));
        assert!(visible[i].x > neutral[i].x + 0.02);
        assert_eq!(visible[i], render(local)[i]);
    }
}
