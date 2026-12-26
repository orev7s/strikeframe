use glam::Vec3;
use strike_stage::{ACTOR, Camera, TARGET};

#[test]
fn projection_round_trips_both_rigs_and_views() {
    for reverse in [false, true] {
        for blocky in [false, true] {
            for (width, height) in [(241, 160), (90, 160), (60, 210)] {
                let camera = Camera::new(width, height, reverse);
                let stage = camera.render(blocky);
                let count = (width * height) as usize;
                assert_eq!(stage.rgb.len(), count);
                assert_eq!(stage.depth.len(), count);
                assert_eq!(stage.world.len(), count);
                assert_eq!(stage.normal.len(), count);
                assert_eq!(stage.object.len(), count);
                let mut coverage = [0; 3];
                for i in 0..count {
                    let id = stage.object[i] as usize;
                    coverage[id] += 1;
                    let world = stage.world[i];
                    let x = (i % width as usize) as f32 + 0.5;
                    let y = (i / width as usize) as f32 + 0.5;
                    let [u, v, t] = camera.project(world);
                    assert!((x - u).abs() < 0.001 && (y - v).abs() < 0.001);
                    assert!(t > 0. && (stage.depth[i] - t).abs() < 0.00002 * t);
                    assert!(stage.rgb[i].iter().all(|v| (0.0..=1.0).contains(v)));
                    let n = Vec3::from_array(stage.normal[i]);
                    assert!((n.length() - 1.0).abs() < 0.00001);
                    if id == 0 {
                        assert_eq!(world[1], 0.);
                        assert_eq!(n, Vec3::Y);
                    } else {
                        assert!((0.0..=2.0001).contains(&world[1]));
                        assert!(x > 1.0 && x < width as f32 - 1.);
                        assert!(y > 1.0 && y < height as f32 - 1.);
                        if !blocky {
                            let axis = Vec3::new(
                                if id == 1 { ACTOR[0] } else { TARGET[0] },
                                world[1].clamp(0.46, 1.54),
                                0.,
                            );
                            let offset = Vec3::from_array(world) - axis;
                            assert!((offset - 0.46 * n).length() < 0.00001);
                        }
                    }
                }
                assert!(coverage.into_iter().all(|n| n > 0));
            }
        }
    }
}

#[test]
fn projected_scale_matches_billboard_basis() {
    for reverse in [false, true] {
        let c = Camera::new(900, 600, reverse);
        let [right, up, forward] = [c.right(), c.up(), c.forward()].map(Vec3::from_array);
        assert!((right.cross(up) + forward).length() < 0.000001);
        for axis in [right, up, forward] {
            assert!((axis.length() - 1.).abs() < 0.000001);
        }
        let project = |p: Vec3| Vec3::from_array(c.project(p.to_array()));
        for center in [Vec3::Y, Vec3::from_array(ACTOR), Vec3::from_array(TARGET)] {
            let p = project(center);
            let scale = c.pixels_per_unit(p.z);
            assert!((project(center + right) - p - Vec3::X * scale).length() < 0.001);
            assert!((project(center + up) - p + Vec3::Y * scale).length() < 0.001);
            assert!((project(center + forward).z - p.z - 1.).abs() < 0.00001);
        }
    }
}

#[test]
fn silhouettes_match_reference_composition_and_occlude_centers() {
    for (reverse, actor, target) in [
        (false, [806., 390.], [584., 500.]),
        (true, [529., 452.], [824., 417.]),
    ] {
        // Measure at half the reference resolution to keep this test inexpensive.
        let camera = Camera::new(640, 380, reverse);
        let stage = camera.render(false);
        for (foot, id, expected) in [(ACTOR, 1, actor), (TARGET, 2, target)] {
            let [x, y, t] = camera.project([foot[0], 1., 0.]);
            assert!((2.0 * x - expected[0]).abs() < 4.);
            assert!((2.0 * y - expected[1]).abs() < 4.);
            let index = y as usize * 640 + x as usize;
            assert_eq!(stage.object[index], id);
            assert!(stage.depth[index] < t);
            assert!(t - stage.depth[index] < 0.75);
            let mean = stage.rgb[index].iter().sum::<f32>() / 3.;
            assert_eq!(mean > 0.35, id == 1);
        }
    }
}

#[test]
fn static_render_is_repeatable() {
    let camera = Camera::new(128, 96, false);
    let a = camera.render(false);
    let b = camera.clone().render(false);
    assert_eq!(a.rgb, b.rgb);
    assert_eq!(a.depth, b.depth);
    assert_eq!(a.normal, b.normal);
    assert_eq!(a.object, b.object);
    assert_eq!(a.world, b.world);
}
