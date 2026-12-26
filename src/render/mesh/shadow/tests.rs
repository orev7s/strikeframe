use super::*;

// Independent scalar, double-precision ray-plane intersection and
// barycentric point test, intentionally with neither a tree nor edge masks.
fn reference([a, b, c]: [Vec3; 3], origin: Vec3, dir: Vec3, limit: f32) -> bool {
    let (a, b, c) = (a.as_dvec3(), b.as_dvec3(), c.as_dvec3());
    let (x, y) = (b - a, c - a);
    let normal = x.cross(y);
    let delta = origin.as_dvec3() - a;
    let t = -delta.dot(normal) / dir.as_dvec3().dot(normal);
    if !(t > 0. && t <= f64::from(limit)) {
        return false;
    }
    let q = delta + dir.as_dvec3() * t;
    let xx = x.dot(x);
    let xy = x.dot(y);
    let yy = y.dot(y);
    let denom = xx * yy - xy * xy;
    let u = (yy * x.dot(q) - xy * y.dot(q)) / denom;
    let v = (xx * y.dot(q) - xy * x.dot(q)) / denom;
    u >= 0. && v >= 0. && u + v <= 1.
}

#[test]
fn disk_and_bvh_match_scalar_visibility() {
    let mut shadows = Shadows::new(None);
    let mut rng = super::super::Random(73);
    let mut point = || vec3(rng.signed(), rng.signed(), rng.signed()) * 1.7;
    let mut faces: Vec<_> = (0..33).map(|_| [point(), point(), point()]).collect();
    faces.push([vec3(-2., 0., 0.), Vec3::Y, vec3(2., 0., 0.)]);
    faces.push([Vec3::X; 3]);
    shadows.push(faces.clone(), 0.8);
    let mut partial = 0;
    for dir in [
        Vec3::Y,
        -Vec3::Y,
        Vec3::X,
        vec3(-0.9, 0.00002, 0.2).normalize(),
    ] {
        for slope in [0., 0.035, 0.6, 2.5] {
            for limit in [0.1, 1.75, f32::INFINITY] {
                for i in 0..10 {
                    let p = if i == 0 { Vec3::ZERO } else { point() };
                    let n = (dir + Vec3::Z * 0.24).normalize();
                    let origin = p + n * (0.0001 + 8. * f32::EPSILON * p.abs().max_element());
                    let beam = Beam::new(origin, dir, limit, slope);
                    let mut expected = 0.;
                    let mut total = 0.;
                    for j in 0..TAPS {
                        let ray = beam.ray(j);
                        let w = n.dot(ray).max(0.);
                        let hit = faces.iter().any(|&t| reference(t, origin, ray, limit));
                        expected += w * if hit { 0.2 } else { 1. };
                        total += w;
                    }
                    let expected = expected / total;
                    let actual = shadows.visibility(p, n, dir, limit, slope);
                    assert!(
                        (actual - expected).abs() < 2e-6,
                        "{p:?} {dir:?} {limit} {slope} {actual} != {expected}"
                    );
                    partial += usize::from((0.21..0.99).contains(&expected));
                }
            }
        }
    }
    assert!(partial > 25 && !shadows.over_budget());
}

fn panel(y: f32) -> Vec<[Vec3; 3]> {
    let [a, b, c, d] = [
        vec3(-1., y, -1.),
        vec3(1., y, -1.),
        vec3(1., y, 1.),
        vec3(-1., y, 1.),
    ];
    vec![[a, b, c], [a, d, c]]
}

#[test]
fn finite_sources_shared_edges_transmission_and_softness() {
    let mut shadows = Shadows::new(None);
    let mut closed = panel(2.);
    closed.extend(panel(2.02));
    shadows.push(closed, 0.5);
    let trace =
        |s: &Shadows, x, end, slope| s.visibility(Vec3::X * x, Vec3::Y, Vec3::Y, end, slope);
    assert_eq!(trace(&shadows, 0., 1.99, 0.), 1.);
    assert_eq!(trace(&shadows, 0., 2.01, 0.), 0.5);
    assert_eq!(trace(&shadows, 0., 4., 0.), 0.5);
    shadows.push(panel(3.), 0.5);
    assert_eq!(trace(&shadows, 0., 4., 0.), 0.25);
    let mut single = Shadows::new(None);
    single.push(panel(2.), 1.);
    assert_eq!(trace(&single, 1., 4., 0.), 0.);
    let mut previous = 0.;
    let mut levels = 0;
    for i in 0..=100 {
        let x = 0.5 + i as f32 * 0.01;
        let v = trace(&single, x, f32::INFINITY, 0.2);
        assert!(v >= previous && v <= 1.);
        levels += usize::from(v > previous);
        previous = v;
    }
    assert!(levels >= 16);
    assert_eq!(trace(&single, 0.86, 4., 0.), 0.);
    assert!(trace(&single, 0.86, 4., 0.2) > 0.);
    assert_eq!(
        single.visibility(Vec3::Y * 2., Vec3::Y, Vec3::Y, 3., 0.2),
        1.
    );
    single.work.store(MAX_WORK, Ordering::Relaxed);
    trace(&single, 0., 4., 0.);
    assert!(single.over_budget());
}

#[test]
fn stage_rays_respect_vertical_caps_and_block_gaps() {
    let foot = Vec3::from(ACTOR);
    let pills = Shadows::new(Some(false));
    let blocks = Shadows::new(Some(true));
    let vertical = |s: &Shadows, p| s.visibility(p, Vec3::Y, Vec3::Y, 1., 0.);
    assert_eq!(vertical(&pills, foot), 0.);
    assert_eq!(vertical(&pills, foot + Vec3::X * 0.47), 1.);
    assert_eq!(vertical(&pills, foot + Vec3::Y * 2.), 1.);
    assert_eq!(blocks.visibility(foot, Vec3::Y, Vec3::Y, 0.65, 0.), 1.);
    assert_eq!(vertical(&blocks, foot), 0.);
    assert_eq!(vertical(&blocks, foot + Vec3::Y * 2.), 1.);
}
