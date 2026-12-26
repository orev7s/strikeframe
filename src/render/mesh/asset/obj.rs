//! Geometry-only OBJ, including the common vertex RGB extension.
use super::*;

fn index(src: &str, len: usize) -> Result<usize> {
    let n = src.parse::<i32>().map_err(|_| "invalid OBJ index")? as i64;
    let i = if n < 0 { len as i64 + n } else { n - 1 };
    if i < 0 || i >= len as i64 {
        return Err(format!("index {n} out of range for {len} values"));
    }
    Ok(i as usize)
}

fn vector(a: &[&str]) -> Result<Vec3> {
    let mut xyz = Vec3::ZERO;
    for (i, v) in a.iter().enumerate() {
        xyz[i] = v.parse().map_err(|_| "invalid number")?;
    }
    if !xyz.is_finite() {
        return Err("expected finite coordinates".into());
    }
    Ok(xyz)
}

struct Reader {
    model: Model,
    positions: Vec<Vertex>,
    normals: Vec<Vec3>,
    uv: usize,
    name: String,
    first: usize,
    z_up: bool,
    budget: usize,
}
impl Reader {
    fn orient(&self, p: Vec3) -> Vec3 {
        if self.z_up {
            Vec3::new(p.x, p.z, -p.y)
        } else {
            p
        }
    }

    fn vertex(&self, word: &str) -> Result<Vertex> {
        let mut parts = word.split('/');
        let mut v = self.positions[index(parts.next().unwrap(), self.positions.len())?];
        let t = parts.next();
        if let Some(uv_index) = t.filter(|s| !s.is_empty()) {
            index(uv_index, self.uv)?;
        }
        if let Some(n) = parts.next() {
            v.n = self.normals[index(n, self.normals.len())?];
        } else if t == Some("") {
            return Err("missing face texture index".into());
        }
        if parts.next().is_some() {
            return Err("malformed face".into());
        }
        Ok(v)
    }

    /// Clip ears in the dominant coordinate plane of the polygon. All new
    /// triangles retain the original corner attributes and winding. A global
    /// budget limits pathological point-in-triangle tests across the file.
    fn polygon(&mut self, mut corners: Vec<Vertex>) -> Result<()> {
        if corners.len() == 3 {
            return self.model.triangle([corners[0], corners[1], corners[2]], 0);
        }
        let normal = corners[1..].windows(2).fold(glam::DVec3::ZERO, |n, edge| {
            let a = corners[0].p.as_dvec3();
            n + (edge[0].p.as_dvec3() - a).cross(edge[1].p.as_dvec3() - a)
        });
        let axis = normal.abs().max_position();
        let winding = normal[axis].signum();
        let cross = |a: Vertex, b: Vertex, c: Vertex| {
            let p = a.p.as_dvec3();
            (b.p.as_dvec3() - p).cross(c.p.as_dvec3() - p)[axis] * winding
        };
        if normal[axis] == 0. {
            return Err("face has no stable winding. Triangulate before export".into());
        }
        while corners.len() > 3 {
            let len = corners.len();
            let mut ear = None;
            for i in 0..len {
                self.budget = self
                    .budget
                    .checked_sub(len)
                    .ok_or("polygon work limit exceeded. Triangulate before export")?;
                let (prev, next) = ((i + len - 1) % len, (i + 1) % len);
                let [a, b, c] = [corners[prev], corners[i], corners[next]];
                if cross(a, b, c) <= 0. {
                    continue;
                }
                let inside = corners.iter().enumerate().any(|(j, &v)| {
                    ![prev, i, next].contains(&j)
                        && cross(a, b, v) >= 0.
                        && cross(b, c, v) >= 0.
                        && cross(c, a, v) >= 0.
                });
                if !inside {
                    self.model.triangle([a, b, c], 0)?;
                    ear = Some(i);
                    break;
                }
            }
            corners.remove(
                ear.ok_or("cannot triangulate this face. Export simple polygons or triangles")?,
            );
        }
        self.model.triangle([corners[0], corners[1], corners[2]], 0)
    }

    fn record(&mut self, line: &str) -> Result<()> {
        // OBJ has no universal axis. Some exporters explicitly declare the
        // up axis in the file header, ahead of the first vertex or normal.
        if self.positions.is_empty()
            && self.normals.is_empty()
            && line.trim().eq_ignore_ascii_case("# up: Z")
        {
            self.z_up = true;
            return Ok(());
        }
        let mut words = line.split('#').next().unwrap().split_whitespace();
        let Some(op) = words.next() else {
            return Ok(());
        };
        let args: Vec<_> = words.take(257).collect();
        if args.len() > 256 {
            return Err("maximum 256 terms per line. Triangulate large faces".into());
        }
        match op {
            "v" if matches!(args.len(), 3 | 6) => {
                let rgb = if args.len() == 6 {
                    vector(&args[3..])?
                } else {
                    Vec3::ONE
                };
                let p = self.orient(vector(&args[..3])?);
                self.positions.push(
                    Vertex {
                        p,
                        n: Vec3::ZERO,
                        rgb,
                        uv: Vec2::ZERO,
                    }
                    .validate()?,
                );
            }
            "vn" if args.len() == 3 => {
                let n = self.orient(vector(&args)?);
                self.normals
                    .push(n.try_normalize().ok_or("invalid vertex normal")?);
            }
            "vt" if (1..=3).contains(&args.len()) => {
                vector(&args)?;
                self.uv += 1;
            }
            "o" | "g" => {
                self.model.part(&self.name, self.first)?;
                self.first = self.model.faces.len();
                self.name = args.join(" ");
                if self.name.len() > 1024 {
                    return Err("part name over 1024 bytes".into());
                }
            }
            "s" => {} // Explicit vn takes precedence, missing normals use flat shading.
            "f" if args.len() >= 3 => {
                let corners = args
                    .iter()
                    .map(|word| self.vertex(word))
                    .collect::<Result<Vec<_>>>()?;
                self.polygon(corners)?;
            }
            "mtllib" | "usemtl" => {
                return Err(
                    "OBJ material libraries unsupported. Export geometry only, or use GLB for materials"
                        .into(),
                );
            }
            _ => {
                return Err(format!(
                    "unsupported or malformed OBJ record '{}'",
                    op.chars().take(48).collect::<String>()
                ));
            }
        }
        if self.positions.len().max(self.normals.len()).max(self.uv) > MAX_VERTICES {
            return Err(format!("over {MAX_VERTICES} vertices, normals or UVs"));
        }
        Ok(())
    }
}

pub(super) fn parse(text: &str) -> Result<Model> {
    let mut reader = Reader {
        model: Model::default(),
        positions: Vec::new(),
        normals: Vec::new(),
        uv: 0,
        name: "Object".into(),
        first: 0,
        z_up: false,
        budget: 32_000_000,
    };
    reader.model.materials.push(Material {
        base: Vec3::ONE,
        texture: None,
        emission: Vec3::ZERO,
        metallic: 0.,
        roughness: 0.65,
        two_sided: true,
    });
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        reader
            .record(line)
            .map_err(|e| format!("OBJ line {}: {e}", i + 1))?;
    }
    reader.model.part(&reader.name, reader.first)?;
    reader.model.vertices = reader.positions.len();
    Ok(reader.model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z_up_converts_positions_and_normals_once() {
        let body = "v 0 2 0\nv 1 2 0\nv 0 2 4\nvn 0 -1 0\nf 1//1 2//1 3//1";
        let z = parse(&format!("# scene\n# up: Z\n{body}")).unwrap();
        assert_eq!(z.bounds(), (Vec3::new(0., 0., -2.), Vec3::new(1., 4., -2.)));
        assert_eq!(z.faces[0].corners[0].n, Vec3::Z);
        let y = parse(&format!("# up: Y\n{body}")).unwrap();
        assert_eq!(y.bounds(), parse(body).unwrap().bounds());
        assert_eq!(y.faces[0].corners[0].n, Vec3::NEG_Y);
    }
    #[test]
    fn concave_notch_preserves_area_and_winding() {
        let polygon = "v 0 0 0\nv 3 0 0\nv 3 3 0\nv 2 3 0\nv 2 1 0\nv 1 1 0\nv 1 3 0\nv 0 3 0";
        for (face, normal) in [
            ("1 2 3 4 5 6 7 8", Vec3::Z),
            ("-1 -2 -3 -4 -5 -6 -7 -8", Vec3::NEG_Z),
        ] {
            let model = parse(&format!("{polygon}\nf {face}")).unwrap();
            assert_eq!(model.faces.len(), 6);
            assert_eq!(model.faces[5].cumulative, 14.);
            assert!(model.faces.iter().all(|f| f.corners[0].n == normal));
        }
        assert!(parse(&format!("{polygon}\nf 1 3 8 2")).is_err());
    }
}
