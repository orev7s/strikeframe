//! Tiled four-sample Z buffer. Process each tile before moving to the next so
//! high-resolution exports do not need four full-frame copies of every layer.
use super::*;
use asset::Material;

const TILE: usize = 32;
const NEAR: f32 = 0.05;
const SAMPLES: [Vec2; 4] = [
    vec2(0.375, 0.125),
    vec2(0.875, 0.375),
    vec2(0.125, 0.625),
    vec2(0.625, 0.875),
];

struct Triangle {
    verts: [Vertex; 3],
    screen: [Vec3; 3],
    layer: usize,
    material: usize,
    bounds: (usize, usize, usize, usize),
}
#[derive(Default, Clone, Copy)]
struct Hit {
    depth: f32,
    rgb: Vec3,
    n: Vec3,
    p: Vec3,
}

fn clip(c: &Canvas, vertices: [Vertex; 3]) -> ([Vertex; 4], usize) {
    let mut out = [Vertex::default(); 4];
    let mut k = 0;
    let depth = vertices.map(|v| c.project(v.p).z);
    for i in 0..3 {
        let j = (i + 1) % 3;
        if depth[i] >= NEAR {
            out[k] = vertices[i];
            k += 1
        }
        if (depth[i] >= NEAR) != (depth[j] >= NEAR) {
            // Always travel from the near endpoint, even on a shared edge.
            let (lo, hi) = if depth[i] < depth[j] { (i, j) } else { (j, i) };
            let t = (NEAR - depth[lo]) / (depth[hi] - depth[lo]);
            let (a, b) = (vertices[lo], vertices[hi]);
            out[k] = Vertex {
                p: a.p.lerp(b.p, t),
                n: a.n.lerp(b.n, t),
                rgb: a.rgb.lerp(b.rgb, t),
            };
            k += 1;
        }
    }
    (out, k)
}

fn project(c: &Canvas, objects: &[Instance]) -> Result<(Vec<Triangle>, Vec<Vec<u32>>)> {
    let cols = c.w.div_ceil(TILE);
    let mut bins = vec![Vec::new(); cols * c.h.div_ceil(TILE)];
    let mut triangles = Vec::new();
    let mut links = 0;
    for (layer, obj) in objects.iter().enumerate() {
        for face in &obj.model.faces {
            let (vertices, n) = clip(c, face.corners.map(|v| obj.pose.transform(v)));
            for k in 2..n {
                let mut verts = [vertices[0], vertices[k - 1], vertices[k]];
                let mut screen = verts.map(|v| c.project(v.p));
                // Snap to a 1/64 pixel grid. Double-precision edge functions
                // then share exactly the same line between opposite windings.
                for p in &mut screen {
                    p.x = (p.x * 64.).round() / 64.;
                    p.y = (p.y * 64.).round() / 64.;
                }
                let [a, b, d] = screen;
                let det = (b - a).truncate().perp_dot((d - a).truncate());
                if det == 0. {
                    continue;
                }
                if det > 0. {
                    if !obj.model.materials[face.material].two_sided {
                        continue;
                    }
                    for v in &mut verts {
                        v.n = -v.n;
                    }
                } else {
                    screen.swap(1, 2);
                    verts.swap(1, 2);
                }
                let bounds = c.bounds(a.min(b).min(d).truncate(), a.max(b).max(d).truncate());
                let (x0, y0, x1, y1) = bounds;
                if c.over_budget() {
                    return Err(format!(
                        "{}: mesh exceeds raster work limit",
                        obj.brush.l.id
                    ));
                }
                if x0 >= x1 || y0 >= y1 {
                    continue;
                }
                for y in (y0 / TILE)..y1.div_ceil(TILE) {
                    for x in (x0 / TILE)..x1.div_ceil(TILE) {
                        links += 1;
                        if links > 4_000_000 {
                            return Err(
                                "mesh covers too many tiles. Reduce size or simplify".into()
                            );
                        }
                        bins[y * cols + x].push(triangles.len() as u32);
                    }
                }
                triangles.push(Triangle {
                    verts,
                    screen,
                    layer,
                    material: face.material,
                    bounds,
                });
            }
        }
    }
    Ok((triangles, bins))
}

fn shade(mat: Material, b: &Brush, base: Vec3, n: Vec3, view: Vec3) -> Vec3 {
    let albedo = base * mat.base * b.l.tint;
    let key = vec3(0.77, 1., 0.46).normalize();
    let fill = vec3(-0.74, 0.35, -0.4).normalize();
    let facing = n.dot(view).clamp(0., 1.);
    let grazing = (1. - facing).powi(3);
    let reflected = (-view).reflect(n);
    let m = mat.metallic;
    let rough = mat.roughness;
    let diffuse = albedo
        * (vec3(0.15, 0.18, 0.24) * (1. + 0.47 * n.y)
            + vec3(0.85, 0.82, 0.77) * n.dot(key).max(0.)
            + vec3(0.32, 0.24, 0.27) * n.dot(fill).max(0.))
        * (1. - 0.76 * m);
    let spec = Vec3::splat(0.05).lerp(albedo, m);
    let fresnel = spec.lerp(Vec3::ONE, grazing * 0.65);
    // Broad overhead window, dark horizon, rose strip along camera left.
    let w = 0.06 + 0.28 * rough;
    let sky = 0.08 + 0.38 * smooth(-0.4, 0.92, reflected.y);
    let window = smooth(0.12 - w, 0.22, reflected.y) * smooth(0.69 + w, 0.51, reflected.y);
    let strip = smooth(0.66 - rough * 0.15, 0.96, reflected.dot(fill));
    let glint = reflected
        .dot(key)
        .max(0.)
        .powf(3. + 140. * (1. - rough).powi(3));
    let specular = fresnel
        * (vec3(0.69, 0.81, 1.) * (sky + window * (1. - rough) * 1.6)
            + vec3(1., 0.56, 0.48) * strip.powi(2) * 1.4
            + vec3(1., 0.94, 0.86) * glint * (4.7 - 4.1 * rough));
    (diffuse + specular + mat.emission * b.l.tint) * b.power
        + b.accent * (grazing * b.l.rim.at(b.t))
}

fn raster(
    c: &Canvas,
    eye: Vec3,
    origin: (usize, usize),
    obj: &Instance,
    tri: &Triangle,
    hits: &mut [[Hit; 4]],
) {
    let (x0, y0, x1, y1) = tri.bounds;
    let (ox, oy) = origin;
    let [a, b, d] = tri.screen;
    let z_inv = vec3(a.z, b.z, d.z).recip();
    let [a, b, d] = tri.screen.map(|p| p.truncate().as_dvec2());
    let edges = [(b, d), (d, a), (a, b)];
    let top_left = edges.map(|(u, v)| v.y < u.y || (u.y == v.y && v.x > u.x));
    let [v0, v1, v2] = tri.verts;
    for y in oy.max(y0)..(oy + TILE).min(y1) {
        for x in ox.max(x0)..(ox + TILE).min(x1) {
            let i = y * c.w + x;
            if let Some(mask) = &obj.mask {
                let invert = obj
                    .brush
                    .l
                    .mask
                    .as_deref()
                    .is_some_and(|name| name.starts_with('!'));
                if (mask.value(i) > 0.) == invert {
                    continue;
                }
            }
            let pixel = &mut hits[(y - oy) * TILE + (x - ox)];
            for (hit, sample) in pixel.iter_mut().zip(SAMPLES) {
                let p = (vec2(x as f32, y as f32) + sample).as_dvec2();
                let e = edges.map(|(u, v)| (v - u).perp_dot(p - u));
                if (0..3).any(|k| e[k] < 0. || (e[k] == 0. && !top_left[k])) {
                    continue;
                }
                let weights = Vec3::from_array(e.map(|x| x as f32));
                let projective = weights * z_inv;
                let sum = projective.element_sum();
                let depth = weights.element_sum() / sum;
                if (hit.depth > 0. && hit.depth <= depth)
                    || c.stage
                        .is_some_and(|stage| stage.depth[i] + obj.brush.l.bias < depth)
                {
                    continue;
                }
                let bary = projective / sum;
                let interp = |u: Vec3, v: Vec3, w: Vec3| u * bary.x + v * bary.y + w * bary.z;
                let pos = interp(v0.p, v1.p, v2.p);
                let n = interp(v0.n, v1.n, v2.n).normalize_or_zero();
                let color = interp(v0.rgb, v1.rgb, v2.rgb);
                let radiance = shade(
                    obj.model.materials[tri.material],
                    &obj.brush,
                    color,
                    n,
                    (eye - pos).normalize_or_zero(),
                );
                *hit = Hit {
                    depth,
                    rgb: radiance,
                    n,
                    p: pos,
                };
            }
        }
    }
}

pub(super) fn draw(c: &mut Canvas, objects: &mut [Instance]) -> Result<()> {
    let (triangles, bins) = project(c, objects)?;
    if triangles.is_empty() {
        return Ok(());
    }
    c.geometry.heads = vec![0; c.w * c.h];
    let cols = c.w.div_ceil(TILE);
    // Recover the optical center and eye without duplicating stage framing.
    let forward = Vec3::from(c.cam.forward());
    let p = c.project(Vec3::ZERO);
    let offset = (p - c.project(p.z * forward)) * 2. / c.ppu(p.z);
    let eye =
        -(p.z * forward + offset.x * Vec3::from(c.cam.right()) - offset.y * Vec3::from(c.cam.up()));
    let mut layers = vec![vec![[Hit::default(); 4]; TILE * TILE]; objects.len()];
    let mut order = Vec::with_capacity(objects.len());
    let mut receivers = vec![Receiver::default(); objects.len()];
    for (bin, queue) in bins.into_iter().enumerate() {
        if queue.is_empty() {
            continue;
        }
        let ox = bin % cols * TILE;
        let oy = bin / cols * TILE;
        let mut active = Vec::new();
        for index in queue {
            let tri = &triangles[index as usize];
            // Triangles were binned in object order.
            if active.last() != Some(&tri.layer) {
                active.push(tri.layer);
                layers[tri.layer].fill([Hit::default(); 4]);
            }
            raster(
                c,
                eye,
                (ox, oy),
                &objects[tri.layer],
                tri,
                &mut layers[tri.layer],
            );
        }
        for y in oy..(oy + TILE).min(c.h) {
            for x in ox..(ox + TILE).min(c.w) {
                let i = y * c.w + x;
                let cell = (y - oy) * TILE + x - ox;
                let mut rgb = Vec3::ZERO;
                let mut opacity = 0.;
                for &k in &active {
                    receivers[k] = Receiver::default()
                }
                for (sample, _) in SAMPLES.iter().enumerate() {
                    order.clear();
                    for &k in &active {
                        let hit = &layers[k][cell][sample];
                        if hit.depth > 0. {
                            order.push((k, *hit))
                        }
                    }
                    order.sort_unstable_by(|a, b| a.1.depth.total_cmp(&b.1.depth));
                    let mut remaining = 0.25;
                    for &(k, hit) in &order {
                        let w = remaining * objects[k].opacity;
                        let r = &mut receivers[k];
                        r.coverage += w;
                        r.z += hit.depth * w;
                        r.p += hit.p * w;
                        r.n += hit.n * w;
                        rgb += hit.rgb * w;
                        opacity += w;
                        remaining -= w;
                        if remaining <= 0. {
                            break;
                        }
                    }
                }
                if opacity <= 0. {
                    continue;
                }
                c.pix[i] = c.pix[i] * (1. - opacity.min(1.)) + rgb.extend(opacity.min(1.));
                for &k in &active {
                    let mut r = receivers[k];
                    if r.coverage <= 0. {
                        continue;
                    }
                    if c.geometry.hits.len() >= 9_000_000 {
                        return Err("mesh exceeds 9 million visible surface pixels".into());
                    }
                    if let Some(matte) = &mut objects[k].matte {
                        matte[i] = r.coverage
                    }
                    r.z /= r.coverage;
                    r.p /= r.coverage;
                    r.n = r.n.normalize_or_zero();
                    r.next = c.geometry.heads[i];
                    c.geometry.hits.push(r);
                    c.geometry.heads[i] = c.geometry.hits.len() as u32;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn near_plane_clip_interpolates_attributes_and_keeps_both_front_edges() {
        let plate = Plate::new(View {
            size: (192, 128),
            bg: Backdrop::Clear,
            reverse: false,
            samples: 1,
            shutter: 0.,
        });
        let c = Canvas::new(&plate);
        let forward = Vec3::from(c.cam.forward());
        let right = Vec3::from(c.cam.right());
        let up = Vec3::from(c.cam.up());
        let origin = -forward * c.project(Vec3::ZERO).z;
        let v = |p, rgb| Vertex {
            p,
            n: -forward,
            rgb,
        };
        let a = v(origin + forward * (NEAR - 0.25) + up, Vec3::X);
        let b = v(origin + forward * (NEAR + 0.25) + right, Vec3::Y);
        let d = v(origin + forward * (NEAR + 0.25) - right, Vec3::Z);
        let (clipped, count) = clip(&c, [a, b, d]);
        assert_eq!(count, 4);
        assert!(clipped.iter().all(|v| c.project(v.p).z >= NEAR - 1e-5));
        assert!(clipped[0].rgb.abs_diff_eq(vec3(0.5, 0.5, 0.), 1e-5));
        assert!(clipped[3].rgb.abs_diff_eq(vec3(0.5, 0., 0.5), 1e-5));
        assert_eq!(clip(&c, [a, a, d]).1, 3);
        assert_eq!(clip(&c, [a, a, a]).1, 0);
    }

    #[test]
    fn projective_surface_matches_the_world_plane() {
        let plate = Plate::new(View {
            size: (240, 160),
            bg: Backdrop::Clear,
            reverse: false,
            samples: 1,
            shutter: 0.,
        });
        let mut canvas = Canvas::new(&plate);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/mesh");
        let doc = crate::scene::Document::parse("scene Demo\nmesh lens path=jewel.glb radius=2.3")
            .unwrap();
        let scene = Scene::compile(&doc, &dir).unwrap();
        let mut cache = Cache::default();
        geometry(
            &mut canvas,
            &plate,
            &scene,
            0.3,
            &mut cache,
            &HashMap::new(),
            &mut HashMap::new(),
        )
        .unwrap();
        let mut full = 0;
        for i in 0..canvas.w * canvas.h {
            for r in canvas.geometry.surfaces(i) {
                let p = canvas.project(r.p);
                // A reader receives the coverage-weighted world point. Even at
                // a silhouette it reprojects inside the actual pixel.
                let x = (i % canvas.w) as f32;
                let y = (i / canvas.w) as f32;
                assert!((x..=x + 1.).contains(&p.x) && (y..=y + 1.).contains(&p.y));
                assert!((p.z - r.z).abs() < 1e-4);
                if r.coverage == 1. {
                    full += 1;
                    assert_eq!(canvas.coverage(i, r.z + 0.1), 0.);
                    assert_eq!(canvas.coverage(i, r.z - 0.1), 1.);
                }
            }
        }
        assert!(full > 300);
    }
}
