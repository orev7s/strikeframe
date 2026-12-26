#![doc = include_str!("../README.md")]

mod floor;
mod rig;

use glam::{Vec2, Vec3, vec2, vec3};
use rig::{Capsule, Hit};

/// Foot anchor for the white actor. Y is up and each figure is two units tall.
pub const ACTOR: [f32; 3] = [1.7, 0.0, 0.0];
/// Foot anchor for the gray target.
pub const TARGET: [f32; 3] = [-1.7, 0.0, 0.0];

const KEY: Vec3 = vec3(0.77, 1.0, 0.46);

/// All buffers are row-major starting in the upper left. Pixel centers are at half integers.
#[derive(Debug)]
pub struct Stage {
    /// Shaded linear RGB, including filtered silhouette coverage.
    pub rgb: Vec<[f32; 3]>,
    /// Positive forward distance at the center of each pixel, in world units.
    pub depth: Vec<f32>,
    /// Outward unit normals in world coordinates.
    pub normal: Vec<[f32; 3]>,
    /// World-space surface positions at the pixel centers.
    pub world: Vec<[f32; 3]>,
    /// Surface ID at pixel center. The floor is 0, actor 1, target 2.
    pub object: Vec<u8>,
}

/// Pinhole camera with fixed front and reverse compositions.
#[derive(Clone, Debug)]
pub struct Camera {
    size: [u32; 2],
    center: Vec2,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    focal: f32,
}

impl Camera {
    /// Create a camera for the given image size. Portrait frames preserve both silhouettes.
    pub fn new(width: u32, height: u32, reverse: bool) -> Self {
        let size = [width, height];
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;

        // Base measurements refer to a 760 px high source window. The constrained span
        // gives tall outputs extra headroom with no clipping of the stage's sides.
        let span = h.min(1.32 * w);
        let (yaw, pitch, scale, offset, shift) = if reverse {
            (-166.7_f32, 27.0_f32, 89.5, vec2(33.5, 55.0), vec2(6.0, 0.0))
        } else {
            (40.4_f32, 33.0_f32, 84.8, vec2(5.8, 74.8), vec2(55.0, -11.0))
        };
        // The principal point accounts for the crop without rolling or stretching the figures.
        let center = vec2(w, h) * 0.5 + shift * (span / 760.0);
        let (sy, cy) = yaw.to_radians().sin_cos();
        let (sp, cp) = pitch.to_radians().sin_cos();
        let right = vec3(cy, 0.0, sy);
        let forward = vec3(sy * cp, -sp, -cy * cp);
        let up = right.cross(forward);
        let ppu = scale * span / 760.0;
        // Keep even the uppermost ray pointed at the plane on very narrow canvases.
        let focal = (19.3 * ppu).max(0.56 * h * cp / sp);
        let aim = Vec3::Y - right * (offset.x / scale) + up * (offset.y / scale);
        let eye = aim - forward * (focal / ppu);
        Self {
            size,
            center,
            eye,
            right,
            up,
            forward,
            focal,
        }
    }

    /// Return screen x, screen y, and linear view depth. Points behind the eye have negative depth.
    #[inline]
    pub fn project(&self, p: [f32; 3]) -> [f32; 3] {
        let delta = Vec3::from_array(p) - self.eye;
        let depth = self.forward.dot(delta);
        let scale = self.pixels_per_unit(depth);
        [
            self.center.x + self.right.dot(delta) * scale,
            self.center.y - self.up.dot(delta) * scale,
            depth,
        ]
    }

    /// World direction toward the right edge of the image.
    #[inline]
    pub fn right(&self) -> [f32; 3] {
        self.right.to_array()
    }

    /// World direction toward the top edge of the image.
    #[inline]
    pub fn up(&self) -> [f32; 3] {
        self.up.to_array()
    }

    /// Unit direction along the optical axis, away from the camera.
    #[inline]
    pub fn forward(&self) -> [f32; 3] {
        self.forward.to_array()
    }

    /// Apparent scale along the billboard basis at a specified view depth.
    #[inline]
    pub fn pixels_per_unit(&self, depth: f32) -> f32 {
        self.focal / depth
    }

    /// Precompute a static background and its surface buffers for reuse throughout a shot.
    pub fn render(&self, blocky: bool) -> Stage {
        let [width, height] = self.size.map(|n| n as usize);
        let len = width * height;
        let mut stage = Stage {
            rgb: vec![[0.; 3]; len],
            depth: vec![0.; len],
            normal: vec![[0., 1., 0.]; len],
            world: vec![[0.; 3]; len],
            object: vec![0; len],
        };
        let dx = self.right / self.focal;
        let dy = -self.up / self.focal;
        // Horizontal scanlines share the same plane depth. A ray's forward component is
        // exactly one, so the ray parameter doubles as the depth throughout the renderer.
        for y in 0..height {
            let start = self.forward + dy * (y as f32 + 0.5 - self.center.y);
            let t = -self.eye.y / start.y;
            let row = floor::Row::new(self, start, t);
            for x in 0..width {
                let i = y * width + x;
                let ray = start + dx * (x as f32 + 0.5 - self.center.x);
                let p = self.eye + t * ray;
                stage.world[i] = [p.x, 0.0, p.z];
                stage.depth[i] = t;
                stage.rgb[i] = row.color(p, ray, blocky).to_array();
            }
        }

        // Restrict the detailed geometry pass to a conservative projected bound per figure.
        for (id, anchor) in [(1, ACTOR), (2, TARGET)] {
            let [cx, cy, depth] = self.project([anchor[0], 1.0, anchor[2]]);
            let extent = self.pixels_per_unit(depth - 1.25) * 1.2 + 1.0;
            let lo = |a: f32| (a - extent) as usize;
            let hi = |a: f32| (a + extent).ceil() as usize;
            let foot = Vec3::from_array(anchor);
            let eye = self.eye - foot;
            for y in lo(cy)..hi(cy).min(height) {
                let start = self.forward + dy * (y as f32 + 0.5 - self.center.y);
                for x in lo(cx)..hi(cx).min(width) {
                    let i = y * width + x;
                    let ray = start + dx * (x as f32 + 0.5 - self.center.x);
                    let mut ground = Vec3::from_array(stage.rgb[i]);
                    let (hit, edge) = if blocky {
                        (rig::cast_blocks(eye, ray), true)
                    } else {
                        let capsule = Capsule::new(eye, ray);
                        // Only pixels within a pixel radius of the capsule edge need multisampling.
                        let error = capsule.silhouette_distance();
                        // Very local diffusion of the upper softbox reflection into the lens.
                        if error > 0.0 && error < 0.38 {
                            let top = (0.44 + (cy - y as f32) * depth / self.focal).clamp(0., 1.);
                            let tint = if id == 1 {
                                vec3(0.026, 0.022, 0.022)
                            } else {
                                vec3(0.009, 0.004, 0.007)
                            };
                            ground += tint * (top * (1.0 - error / 0.38).powi(3));
                            stage.rgb[i] = ground.to_array();
                        }
                        if error > depth / self.focal {
                            continue;
                        }
                        (capsule.hit(), error.abs() < depth / self.focal)
                    };
                    if let Some(hit) = hit
                        && hit.depth < stage.depth[i]
                    {
                        stage.normal[i] = hit.normal.to_array();
                        stage.depth[i] = hit.depth;
                        stage.world[i] = (foot + hit.point).to_array();
                        stage.object[i] = id;
                    }

                    let color = if blocky {
                        sample_pixel::<2>(dx, dy, ray, ground, id, |r| rig::cast_blocks(eye, r))
                    } else if edge {
                        sample_pixel::<4>(dx, dy, ray, ground, id, |r| Capsule::new(eye, r).hit())
                    } else {
                        hit.map_or(ground, |h| rig::shade(h, ray, id))
                    };
                    stage.rgb[i] = color.to_array();
                }
            }
        }
        stage
    }
}

fn sample_pixel<const N: usize>(
    dx: Vec3,
    dy: Vec3,
    ray: Vec3,
    ground: Vec3,
    id: u8,
    cast: impl Fn(Vec3) -> Option<Hit>,
) -> Vec3 {
    let mut color = Vec3::ZERO;
    for y in 0..N {
        for x in 0..N {
            let sub = |n: usize| (n as f32 + 0.5) / N as f32 - 0.5;
            let r = ray + sub(x) * dx + sub(y) * dy;
            color += cast(r).map_or(ground, |h| rig::shade(h, r, id));
        }
    }
    color / (N * N) as f32
}
