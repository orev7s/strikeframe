//! Public-scene coverage for direct lights and the original spill path.
use glam::Vec4;
use std::path::Path;
use strike_stage::Camera;
use strikeframe::{
    render::{Engine, HdrRenderer, View},
    scene::{Backdrop, Document, Scene},
};

fn compile(layers: &str) -> Result<Scene, String> {
    let source = format!("scene Studio size=192x128 fps=24 dur=1.25 bloom=0\n{layers}");
    Scene::compile(&Document::parse(&source)?, Path::new("examples/mesh"))
}
fn scene(layers: &str) -> Scene {
    compile(layers).unwrap()
}
fn base(layers: &str, time: f32) -> Vec<Vec4> {
    let s = scene(layers);
    HdrRenderer::new(&s, View::new(&s))
        .unwrap()
        .frame(time)
        .unwrap()
        .base
}

#[test]
fn controls_are_opt_in_bounded_and_diagnosed_by_layer() {
    for (bad, detail) in [
        ("type=laser", "type"),
        ("size=2", "type"),
        ("type=sun range=1", "range"),
        ("type=sun angle=0,46", "angle"),
        ("type=area radius=2", "range"),
        ("type=point to=actor", "to"),
        ("type=point cone=20", "cone"),
        ("type=point kelvin=~6400,12001", "kelvin"),
        ("type=spot feather=1.01", "feather"),
        ("type=spot cone=0", "cone"),
        ("type=spot pos=actor to=actor", "aim"),
        ("type=spot blend=over", "blend"),
        ("type=area bias=.3", "bias"),
        ("type=area falloff=-1", "falloff"),
        ("type=area size=17", "size"),
        ("type=area shadow=.1,2", "shadow"),
        ("type=area softness=5", "softness"),
        ("type=area diffuse=5", "diffuse"),
        ("type=area specular=-1", "specular"),
    ] {
        let error = compile(&format!("light pin {bad}")).unwrap_err();
        assert!(error.contains("(pin)") && error.contains(detail), "{error}");
    }
    let legacy = scene("light pulse");
    assert!(legacy.layers[0].light.is_none());
    assert_eq!(legacy.layers[0].peak(), 0.06);
    let s = scene("light aim type=spot pos=center x=-1,1 to=center");
    let mut e = Engine::new();
    assert!(
        e.frame(&s, 0.5, View::new(&s))
            .unwrap_err()
            .contains("coincide")
    );
    let many = (0..33)
        .map(|i| format!("light l{i} type=point\n"))
        .collect::<String>();
    let overloaded = scene(&many);
    assert!(
        e.frame(&overloaded, 0.5, View::new(&overloaded))
            .unwrap_err()
            .contains("32 active")
    );
    let silent = scene(&many.replace("type=point", "type=point range=0"));
    let v = View::new(&silent);
    assert!(e.frame(&silent, 0.5, v).unwrap() == e.neutral(v).unwrap());
}

#[test]
fn steady_output_offsets_and_falloff_use_world_coordinates() {
    let none = base("", 0.);
    let fixed = "light focus type=spot pos=0,4,0 to=0,0,0 cone=30 feather=0 range=7";
    let center = base(fixed, 0.);
    assert!(center != none && center == base(fixed, 0.93));
    let animated = format!("{fixed} x=-1,1 aim_z=~1,-1");
    assert!(center == base(&animated, 0.5));
    assert!(base(&animated, 0.25) == base(&format!("{fixed} x=-.5 aim_z=.6875"), 0.));
    assert!(base(&format!("{fixed} aim_z=3"), 0.) != center);
    assert!(base(&fixed.replace("range=7", "range=1"), 0.) == none);
    assert!(base(&fixed.replace("feather=0", "feather=1"), 0.) != center);
    assert!(base("light disk type=area pos=0,4,0 to=0,6,0", 0.) == none);
    assert!(base("light disk type=area pos=0,4,0 to=floor", 0.) != none);
    let sun = "light key type=sun pos=0,4,0 to=0,0,0";
    assert!(base(sun, 0.) == base(&format!("{sun} x=2 aim_x=2"), 0.));
    assert!(base(sun, 0.) != base(&format!("{sun} angle=28"), 0.));
    let point = "light p type=point pos=0,1.5,0 size=0 range=6";
    let flat = base(&format!("{point} falloff=0"), 0.);
    let inverse = base(point, 0.);
    let [x, y, _] = Camera::new(192, 128, false).project([0., 0., 0.]);
    let i = y as usize * 192 + x as usize;
    assert!(inverse[i].x > flat[i].x && flat[i].x > none[i].x);
}

#[test]
fn color_temperature_and_strength_multiply_linear_light() {
    let empty = base("", 0.);
    let common = "light key type=point pos=0,2,0";
    let white = base(common, 0.);
    assert!(white == base(&format!("{common} kelvin=6500 color=fff"), 0.));
    let warm = base(
        &format!("{common} kelvin=~1800,12000 power=.25,.75 spill=2"),
        0.,
    );
    let cool = base(&format!("{common} kelvin=12000 opacity=.5"), 0.);
    let i = white
        .iter()
        .zip(&empty)
        .position(|(a, b)| (*a - *b).truncate().min_element() > 0.04)
        .unwrap();
    let ratio =
        |pixels: &[Vec4]| 2. * (pixels[i] - empty[i]).truncate() / (white[i] - empty[i]).truncate();
    assert!(ratio(&warm).abs_diff_eq(glam::vec3(1., 0.221, 0.), 0.002));
    assert!(ratio(&cool).abs_diff_eq(glam::vec3(0.523, 0.668, 1.), 0.002));
    assert!(
        base(&format!("{common} color=f00"), 0.)
            .iter()
            .zip(empty)
            .all(|(p, q)| p.y == q.y && p.z == q.z && p.w == q.w)
    );
}

#[test]
fn masks_partition_receivers_and_a_light_can_drive_another_layer() {
    let mut e = Engine::new();
    for bg in [Backdrop::Stage, Backdrop::Blocky] {
        for reverse in [false, true] {
            let scene = scene("light key type=sun");
            let v = View {
                bg,
                reverse,
                ..View::new(&scene)
            };
            let full = e.frame(&scene, 0.5, v).unwrap();
            let clean = e.neutral(v).unwrap().to_vec();
            let mut render = |body: &str| e.frame(&compile(body).unwrap(), 0.5, v).unwrap();
            let a = render("light key type=sun mask=target");
            let b = render("light key type=sun mask=!target");
            assert!(a != clean && b != clean);
            for i in 0..full.len() {
                assert!(
                    (a[i] == full[i] && b[i] == clean[i]) || (a[i] == clean[i] && b[i] == full[i])
                );
            }
            let driven = render(
                "light key type=sun mask=target\nfield dye expr=1 radius=2 blend=over color=00f bias=2 mask=key",
            );
            assert!(driven != a);
            assert!(render("light key type=sun at=.8\nlight fill type=sun mask=key") == clean);
            assert!(render("light key type=sun at=.8\nlight fill type=sun mask=!key") == full);
        }
    }
}

#[test]
fn transparent_layers_require_geometry_and_preserve_fractional_hdr_coverage() {
    let lights =
        "light key type=area pos=-2,3,2 to=center size=.7 power=6\nlight fill type=sun power=2";
    let mesh = "mesh wing path=sunwing.glb clip=Unfurl pos=center power=0 radius=2 angle=-31 pitch=-22 opacity=.5";
    let render = |body: &str| {
        let mut s = scene(body);
        s.bloom = 0.85;
        let v = View {
            bg: Backdrop::Clear,
            ..View::new(&s)
        };
        HdrRenderer::new(&s, v).unwrap().frame(0.8).unwrap()
    };
    let empty = render(lights);
    assert!(
        empty
            .base
            .iter()
            .chain(&empty.bloom)
            .all(|&p| p == Vec4::ZERO)
    );
    let unlit = render(mesh);
    let lit = render(&format!("{lights}\n{mesh}"));
    let order = render(&format!("{mesh}\n{lights}"));
    assert!(lit.base == order.base);
    assert!(unlit.base.iter().any(|p| p.w == 0.5));
    assert!(unlit.base.iter().all(|p| p.truncate() == glam::Vec3::ZERO));
    assert!(
        lit.base
            .iter()
            .zip(&unlit.base)
            .all(|(p, q)| p.w == q.w && (q.w != 0. || *p == *q))
    );
    assert!(lit.base.iter().any(|p| p.max_element() > 1.));
    assert!(lit.bloom.iter().all(|p| p.w == 0.));
    assert!(lit.bloom.iter().any(|p| p.max_element() > 0.1));
}

#[test]
fn shutter_integrates_each_source_and_aim_before_bloom() {
    let s = scene(
        "light mov type=spot pos=0,3,2 to=floor x=-4,4 aim_x=4,-4 kelvin=2200,9000 cone=18 feather=0 shadow=.8",
    );
    let v = View {
        shutter: 1.,
        ..View::new(&s)
    };
    let mut single = HdrRenderer::new(&s, v).unwrap();
    let mut blur = HdrRenderer::new(&s, View { samples: 2, ..v }).unwrap();
    let a = single.frame(0.5 - 0.25 / 24.).unwrap().base;
    let b = single.frame(0.5 + 0.25 / 24.).unwrap().base;
    assert!(a != b);
    let mid = blur.frame(0.5).unwrap().base;
    assert!(
        a.iter()
            .zip(b)
            .zip(&mid)
            .all(|((&a, b), &m)| a + (b - a) * 0.5 == m)
    );
    assert!(blur.frame(0.2).unwrap().base != mid);
    assert!(blur.frame(0.5).unwrap().base == mid);
}

#[test]
fn diffuse_and_gloss_controls_separate_on_a_dark_metallic_mesh() {
    let render = |params: &str| {
        let s = scene(&format!(
            "mesh jewel path=jewel.glb power=0 angle=-42 pitch=-16 radius=2\nlight softbox type=area pos=-2,4,2 to=center {params}"
        ));
        let v = View {
            bg: Backdrop::Clear,
            ..View::new(&s)
        };
        HdrRenderer::new(&s, v).unwrap().frame(0.35).unwrap().base
    };
    let both = render("");
    let diffuse = render("specular=0");
    let gloss = render("diffuse=0");
    let broad = render("diffuse=0 size=4");
    assert!(diffuse.iter().any(|p| p.truncate().max_element() > 0.02));
    assert!(gloss.iter().any(|p| p.truncate().max_element() > 0.02));
    assert!(gloss != broad);
    for ((p, a), b) in both.iter().zip(diffuse).zip(gloss) {
        assert!(p.truncate().abs_diff_eq((a + b).truncate(), 2e-5));
        assert!(p.w == a.w && p.w == b.w);
    }
}

#[test]
fn translated_sources_and_targets_stay_stable_across_shutter_samples_and_threads() {
    let s = scene(
        "mesh wings path=sunwing.glb clip=Unfurl pos=0,2.8,0 radius=1.45 pitch=-25 angle=-37 power=0
        light pool type=spot pos=-2,6,-1 to=floor aim_z=-1,1 x=.5,-.5 cone=35 feather=.1 shadow=.83
        light edge type=area pos=2,4,1 to=target size=.25,1.6 kelvin=2800,10500
        light cool type=sun pos=-2,1,5 to=actor angle=0,20 mask=wings"
    );
    let render = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let v = View {
                    samples: 3,
                    reverse: true,
                    ..View::new(&s)
                };
                let mut engine = Engine::new();
                let live = engine.frame(&s, 0.78, v).unwrap();
                assert!(live != engine.frame(&s, 0.34, v).unwrap());
                assert!(live == engine.frame(&s, 0.78, v).unwrap());
                assert!(engine.frame(&s, 1.1, v).unwrap() == engine.neutral(v).unwrap());
                live
            })
    };
    assert!(render(1) == render(4));
}
