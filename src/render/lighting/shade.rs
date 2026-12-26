use super::*;
use mesh::{Response, Shadows};

// Direct-light response for the charcoal floor, warm white actor and satin
// gray target. The existing neutral plate contains the ambient rig.
pub(super) const STAGE: [Response; 3] = [
    Response {
        albedo: vec3(0.071, 0.083, 0.098),
        roughness: 0.89,
        metallic: 0.,
    },
    Response {
        albedo: vec3(0.69, 0.66, 0.61),
        roughness: 0.55,
        metallic: 0.,
    },
    Response {
        albedo: vec3(0.225, 0.239, 0.265),
        roughness: 0.36,
        metallic: 0.,
    },
];

impl Lamp {
    #[inline]
    pub(super) fn shade(
        &self,
        p: Vec3,
        n: Vec3,
        eye: Vec3,
        mat: &Response,
        shadows: Option<&Shadows>,
    ) -> Vec3 {
        let (dir, distance, mut energy, slope) = if self.kind == LightType::Sun {
            (self.axis, f32::INFINITY, 1., self.radius)
        } else {
            let delta = self.source - p;
            let d2 = delta.length_squared();
            if d2 >= self.range_sq || d2 < 1e-12 {
                return Vec3::ZERO;
            }
            let d = d2.sqrt();
            let inv = d.recip();
            let l = delta * inv;
            let aim = self.axis.dot(l);
            let facing = match self.kind {
                LightType::Spot => {
                    if aim <= self.outer {
                        return Vec3::ZERO;
                    }
                    // A nominally hard cone still integrates one projected
                    // pixel inside its rim to avoid a stair-stepping edge.
                    let edge = self.pixel_edge * eye.distance(p) * inv;
                    let inner = self.inner.max(self.outer + edge).min(1.);
                    smooth(self.outer, inner, aim)
                }
                // A uniform, one-sided disk seen obliquely subtends a smaller
                // solid angle. Use its projected area and a circular lobe of
                // equal apparent area, avoiding per-pixel emitter sampling.
                LightType::Area => aim.clamp(0., 1.),
                _ => 1.,
            };
            if facing <= 0. {
                return Vec3::ZERO;
            }
            // Unit response at three world units for a small source. The
            // finite-source core tames the singularity before range filtering.
            let inverse_square = 10. / (1. + d2 + self.radius * self.radius);
            let attenuation = match self.falloff {
                2. => inverse_square,
                0. => 1.,
                1. => inverse_square.sqrt(),
                4. => inverse_square * inverse_square,
                exponent => inverse_square.powf(0.5 * exponent),
            };
            let window = 1. - (d2 / self.range_sq).powi(2);
            let radius = if self.kind == LightType::Area {
                self.radius * facing.sqrt()
            } else {
                self.radius
            };
            (l, d, facing * attenuation * window * window, radius * inv)
        };
        // Approximate the cosine integrated over the apparent source at the
        // terminator. It agrees with Lambert outside its angular radius.
        let nl = n.dot(dir).clamp(-1., 1.);
        let spread_sq = slope * slope / (1. + slope * slope);
        let cosine = if nl * nl >= spread_sq {
            nl.max(0.)
        } else {
            let spread = spread_sq.sqrt();
            0.25 * (nl + spread).powi(2) / spread
        };
        if cosine <= 0. {
            return Vec3::ZERO;
        }
        if let Some(casters) = shadows {
            let visible = casters.visibility(p, n, dir, distance, slope * self.softness);
            energy *= 1. - self.shadow * (1. - visible);
            if energy <= 0. {
                return Vec3::ZERO;
            }
        }
        let diffuse = mat.albedo * (self.diffuse * (1. - mat.metallic) * cosine);
        if self.specular == 0. || nl <= 0. {
            return diffuse * energy;
        }

        // GGX with a broadened half-vector lobe, Schlick Fresnel and a
        // bounded masking term. Floor the lobe width for subpixel stability.
        let view = (eye - p).normalize_or_zero();
        let nv = n.dot(view).clamp(0., 1.);
        let half = (view + dir).normalize_or_zero();
        let nh2 = n.dot(half).clamp(0., 1.).powi(2);
        let a2 = (mat.roughness.powi(4).max(0.009) + 0.25 * spread_sq).min(1.);
        let distribution = a2 / (1. + (a2 - 1.) * nh2).powi(2);
        let k = (1. + mat.roughness).powi(2) * 0.125;
        let visibility = 0.25 * nl / ((nv * (1. - k) + k) * (nl * (1. - k) + k));
        let base = Vec3::splat(0.04).lerp(mat.albedo, mat.metallic);
        let fresnel = base.lerp(Vec3::ONE, (1. - view.dot(half).clamp(0., 1.)).powi(5));
        let specular = fresnel * (self.specular * distribution * visibility);
        (diffuse + specular) * energy
    }
}
