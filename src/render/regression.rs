use super::*;
use crate::scene::Document;
use rayon::prelude::*;

fn scene(layers: &str) -> Result<Scene> {
    let src = format!("scene test size=239x171 dur=2s fps=60 bg=clear bloom=0\n{layers}");
    Scene::compile(&Document::parse(&src)?, Path::new("."))
}

fn pixel(rgba: &[u8], v: View, world: Vec3) -> [u8; 4] {
    let (w, h) = v.size;
    let [x, y, _] = Camera::new(w, h, v.reverse).project(world.to_array());
    rgba.as_chunks::<4>().0[y as usize * w as usize + x as usize]
}

#[test]
fn field_bounds_clip_rotated_coordinates_without_remapping() {
    let mut engine = Engine::new();
    for plane in ["face", "ground", "vertical"] {
        let layer = format!("field wash pos=0,1,0 radius=3 angle=35 plane={plane} blend=over");
        let clipped = scene(&format!(
            "{layer} bounds=-.7,-.14,.4,.8 expr=\".4+.25*x+.2*y\""
        ))
        .unwrap();
        let masked = scene(&format!(
            "{layer} expr=\"(.4+.25*x+.2*y)*step(-.7,x)*step(x,.4)*step(-.14,y)*step(y,.8)\""
        ))
        .unwrap();
        for reverse in [false, true] {
            let v = View {
                reverse,
                ..View::new(&clipped)
            };
            let a = engine.frame(&clipped, 0.2, v).unwrap();
            let b = engine.frame(&masked, 0.2, v).unwrap();
            assert!(a == b, "clip differs for {plane} reverse={reverse}");
            let world = |uv: Vec2| {
                let q = turn(35_f32.to_radians()).rotate(uv) * 3.;
                let cam = Camera::new(v.size.0, v.size.1, reverse);
                let (u, w) = match plane {
                    "vertical" => (Vec3::X, Vec3::Y),
                    "ground" => (Vec3::X, Vec3::Z),
                    _ => (Vec3::from_array(cam.right()), Vec3::from_array(cam.up())),
                };
                Vec3::Y + u * q.x + w * q.y
            };
            assert!(pixel(&a, v, world(vec2(-0.42, 0.58)))[3] > 64);
            assert_eq!(pixel(&a, v, world(vec2(0., -0.6)))[3], 0);
        }
    }
    for invalid in [
        "0,1",
        "0,0,1,1,1",
        "0,0,0,1",
        "-1,-.1,1,-.2",
        "-1,0,2,1",
        "-1,NaN,.1,1",
    ] {
        let err = scene(&format!("field box expr=1 bounds={invalid}")).unwrap_err();
        let detail = if invalid.contains("NaN") {
            "finite"
        } else {
            "bounds"
        };
        assert!(err.contains(detail), "{err}");
    }
}

#[test]
fn field_accent_affects_tint_but_preserves_coverage() {
    let mut engine = Engine::new();
    let render = |engine: &mut Engine, value: &str, extra: &str| {
        let s = scene(&format!(
            "field ink expr={value} color=f00 blend=over {extra}"
        ))
        .unwrap();
        let v = View::new(&s);
        let frame = engine.frame(&s, 0.5, v).unwrap();
        pixel(&frame, v, s.layers[0].pos)
    };
    assert_eq!(render(&mut engine, "1", ""), [255, 0, 0, 255]);
    assert_eq!(render(&mut engine, "1", "accent=00f"), [0, 0, 255, 255]);
    let half = render(&mut engine, ".5", "accent=00f");
    assert_eq!(half, [188, 0, 188, 128]);
    assert_eq!(render(&mut engine, ".5", ""), [255, 0, 0, 128]);
}

#[test]
fn sweep_controls_beam_and_bolt_contact_and_peak_time() {
    for (kind, default) in [("beam", 0.11), ("bolt", 0.06)] {
        let layer = format!("{kind} arc at=.2s dur=1s count=0 jitter=0 width=.1");
        let original = scene(&layer).unwrap();
        let explicit = scene(&format!("{layer} sweep={default}")).unwrap();
        let slow = scene(&format!("{layer} sweep=.6")).unwrap();
        assert_eq!(original.layers[0].peak(), 0.2 + default);
        assert_eq!(slow.layers[0].peak(), 0.8);
        let v = View::new(&original);
        let mut e = Engine::new();
        for t in [0.23, 0.36, 0.8] {
            let frame = e.frame(&original, t, v).unwrap();
            assert!(frame == e.frame(&explicit, t, v).unwrap());
            if t >= 0.36 {
                let target = original.layers[0].to;
                assert!(pixel(&frame, v, target)[3] > 0);
                let later = e.frame(&slow, t, v).unwrap();
                assert_eq!(pixel(&later, v, target)[3] > 0, t >= 0.8);
            }
        }
        for invalid in ["0", "1.01"] {
            assert!(scene(&format!("{layer} sweep={invalid}")).is_err());
        }
    }
}

#[test]
fn unused_options_are_diagnosed_by_kind_and_key() {
    for (kind, key, value) in [
        ("smoke", "accent", "fff"),
        ("fire", "accent", "fff"),
        ("ink", "accent", "fff"),
        ("warp", "accent", "fff"),
        ("light", "accent", "fff"),
        ("ring", "angle", "30"),
        ("halo", "angle", "30"),
        ("light", "angle", "30"),
        ("warp", "angle", "30"),
    ] {
        let error = scene(&format!("{kind} sample {key}={value}")).unwrap_err();
        assert!(
            error.contains(&format!("{kind} does not support {key}")),
            "{error}"
        );
    }
}

#[test]
fn nested_rendering_shares_only_generated_stages_and_preserves_results() {
    fn send<T: Send>() {}
    send::<Engine>();
    let scene = scene(
        "fire a grid=32 pos=center\nink b grid=32 pos=actor\nfield c expr=\"noise(x,y)\" radius=3",
    )
    .unwrap();
    let view = View {
        bg: Backdrop::Stage,
        samples: 3,
        ..View::new(&scene)
    };
    let pool = |n| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap()
    };
    let single = pool(1).install(|| Engine::new().frame(&scene, 0.31, view).unwrap());
    let cache = StageCache::default();
    let mut engines: Vec<_> = (0..12)
        .map(|_| Engine::with_stage_cache(cache.clone()))
        .collect();
    pool(4).install(|| {
        engines.par_iter_mut().for_each(|engine| {
            let image = engine.frame(&scene, 0.31, view).unwrap();
            assert!(image == single);
            let stage = engine.plate.clone().unwrap();
            engine
                .frame(
                    &scene,
                    0.34,
                    View {
                        bg: Backdrop::Clear,
                        ..view
                    },
                )
                .unwrap();
            assert!(Arc::strong_count(engine.plate.as_ref().unwrap()) == 1);
            assert!(engine.frame(&scene, 0.31, view).unwrap() == single);
            assert!(Arc::ptr_eq(engine.plate.as_ref().unwrap(), &stage));
        })
    });
    let stage = engines[0].plate.as_ref().unwrap();
    assert!(
        engines
            .iter()
            .all(|e| Arc::ptr_eq(e.plate.as_ref().unwrap(), stage))
    );
    let mut engine = Engine::with_stage_cache(cache.clone());
    for reverse in [false, true] {
        engine
            .neutral(View {
                bg: Backdrop::Blocky,
                reverse,
                ..view
            })
            .unwrap();
    }
    let entries = cache.0.lock().unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|p| p.bg == Backdrop::Blocky));
}
