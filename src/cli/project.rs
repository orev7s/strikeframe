//! Static stage coordinates. No scene, assets, rasterization or occlusion test.
use clap::Args;
use serde_json::{Value, json};
use std::ffi::OsString;
use strike_stage::Camera;
use strikeframe::scene::{self, Result};

pub(super) const HELP: &str = "\
Examples
  fx project target actor center -1,1,0 --size 900x600
  fx project foot base --size 360x640 --reverse
  fx project .68,.36 --y 1

Points stay in input order. px and uv start at the top left, right and down.
Pixel centers start at (.5,.5). uv = px / size. Depth is forward distance in
world units. At or behind the eye px and uv are null. in_frame tests bounds
only. Match the shot's size and view. No layer offsets or plate placement.

With --y, use U,V in 0..1. Paste the returned pos into a layer as pos=X,Y,Z.";

#[derive(Args)]
pub(super) struct Project {
    /// actor, target, center, base, foot, floor or X,Y,Z
    #[arg(required = true, value_name = "POINT")]
    points: Vec<String>,
    /// Output dimensions
    #[arg(long, value_name = "WIDTHxHEIGHT", default_value = "900x600")]
    size: String,
    /// Use the reverse camera
    #[arg(long)]
    reverse: bool,
    /// Instead intersect each U,V ray with the plane at this world Y
    #[arg(long, value_name = "HEIGHT", allow_hyphen_values = true)]
    y: Option<f32>,
}

// Clap's negative-number mode rejects tuples. Allowing arbitrary hyphens
// on a variadic positional would swallow --size and --reverse after points.
pub(super) fn protect_tuples(args: &mut [OsString]) {
    for arg in args {
        if let Some(s) = arg.to_str()
            && s.starts_with('-')
            && !s.starts_with("--")
            && s.contains(',')
        {
            *arg = format!(" {s}").into();
        }
    }
}

impl Project {
    pub(super) fn run(self) -> Result<Value> {
        let (w, h) = scene::size(&self.size)?;
        let camera = Camera::new(w, h, self.reverse);
        let anchors = scene::anchors();
        let mut points = Vec::new();
        for input in &self.points {
            let input = input.trim();
            let (world, [x, y], uv, depth) = if let Some(y) = self.y {
                let [u, v] = parse_uv(input)?;
                let px = [u * w as f32, v * h as f32];
                let (world, depth) = intersect(&camera, input, y, px)?;
                // Preserve exact input edges for the bounds test.
                (world, px, [u, v], depth)
            } else {
                let world = scene::point(input, &anchors)?.to_array();
                let [x, y, depth] = camera.project(world);
                (world, [x, y], [x / w as f32, y / h as f32], depth)
            };
            let front = depth > 0.;
            let mut point = json!({
                "world":world, "depth":depth,
                "px":front.then_some([x,y]),
                "uv":front.then_some(uv),
                "in_frame":front && (0.0..w as f32).contains(&x) && (0.0..h as f32).contains(&y)
            });
            if self.y.is_some() {
                let [x, y, z] = world;
                point["pos"] = json!(format!("{x},{y},{z}"));
            } else if anchors.contains_key(input) {
                point["name"] = json!(input);
            }
            points.push(point);
        }
        Ok(json!({"size":[w,h],"reverse":self.reverse,"points":points}))
    }
}

fn parse_uv(input: &str) -> Result<[f32; 2]> {
    let invalid = || format!("expected U,V in 0..1 with --y, got '{input}'");
    let (u, v) = input.split_once(',').ok_or_else(invalid)?;
    let unit = |s: &str| {
        s.parse::<f32>()
            .ok()
            .filter(|v| (0.0..=1.).contains(v))
            .ok_or_else(invalid)
    };
    Ok([unit(u)?, unit(v)?])
}

fn intersect(camera: &Camera, input: &str, y: f32, px: [f32; 2]) -> Result<([f32; 3], f32)> {
    if !(-128.0..=128.).contains(&y) {
        return Err("--y needs a world height in -128..128".into());
    }
    let world = camera
        .at_height(px, y)
        .ok_or_else(|| format!("ray '{input}' misses Y={y} in front of the camera"))?;
    if world.iter().any(|v| !(-128.0..=128.).contains(v)) {
        return Err(format!(
            "'{input}' at Y={y} exceeds the scene point range -128..128"
        ));
    }
    let [x, y, depth] = camera.project(world);
    if depth <= 0. || (px[0] - x).abs() > 0.05 || (px[1] - y).abs() > 0.05 {
        return Err(format!(
            "'{input}' intersects too close to the eye. Change --y"
        ));
    }
    Ok((world, depth))
}
