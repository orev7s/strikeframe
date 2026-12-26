//! Opt-in direct lights. Evaluate tracks once per shutter sample, collect only
//! visible receivers in the geometry pass, and accumulate in layer order.
mod bounds;
mod shade;

use super::*;
use crate::scene::{LightType, StudioLight};
use rayon::prelude::*;

#[derive(Default)]
pub(super) struct Rig(Vec<(usize, Lamp)>);

struct Lamp {
    kind: LightType,
    source: Vec3,
    axis: Vec3, // points toward source, opposite to emission
    energy: Vec3,
    range_sq: f32,
    falloff: f32,
    radius: f32,
    outer: f32,
    inner: f32,
    pixel_edge: f32,
    diffuse: f32,
    specular: f32,
    shadow: f32,
    softness: f32,
}

impl Rig {
    pub(super) fn prepare(
        &mut self,
        i: usize,
        l: &Layer,
        s: &StudioLight,
        time: f32,
        focal: f32,
    ) -> Result<()> {
        if !l.visible || time < l.start || time >= l.end() || l.force == 0. || l.spill == 0. {
            return Ok(());
        }
        let b = Brush::evaluate(l, time);
        let t = b.t;
        let energy = b.rgb * temperature(s.kelvin.at(t)) * l.spill;
        let range = s.range.at(t);
        let diffuse = s.diffuse.at(t);
        let specular = s.specular.at(t);
        if energy.max_element() == 0.
            || b.opacity() == 0.
            || diffuse + specular == 0.
            || (s.kind != LightType::Sun && range == 0.)
        {
            return Ok(());
        }
        if self.0.len() >= 32 {
            return Err(format!(
                "{}: maximum 32 active studio lights per sample. Stagger layers or mute a light",
                l.id
            ));
        }
        // The source and aim have independent tracks, even if the starting
        // point of both is the same anchor. Check actual subframe positions.
        let delta = b.pos - s.target(l.to, t);
        if s.kind != LightType::Point && delta.length_squared() < 1e-8 {
            return Err(format!(
                "{}: light position and aim coincide at {time:.6}s. Adjust pos, to or offsets",
                l.id
            ));
        }
        let half = 0.5 * s.cone.at(t).to_radians();
        let (sine, outer) = half.sin_cos();
        // Concentrate narrower beams without the singularity of dividing by
        // their solid angle. Gain approaches 4x as the aperture closes.
        let gain = if s.kind == LightType::Spot {
            (0.25 + 0.75 * sine * sine).recip()
        } else {
            1.
        };
        self.0.push((
            i,
            Lamp {
                kind: s.kind,
                source: b.pos,
                axis: delta.normalize_or_zero(),
                energy: energy * gain,
                range_sq: range * range,
                falloff: s.falloff.at(t),
                radius: if s.kind == LightType::Sun {
                    (b.angle * 0.5).tan()
                } else {
                    s.size.at(t)
                },
                outer,
                inner: (half * (1. - s.feather.at(t))).cos(),
                pixel_edge: sine / focal,
                diffuse,
                specular,
                shadow: s.shadow.at(t),
                softness: s.softness.at(t),
            },
        ));
        Ok(())
    }

    pub(super) fn bind(&self, c: &mut Canvas, bg: Backdrop) {
        c.studio = !self.0.is_empty();
        if self.0.iter().any(|(_, l)| l.shadow > 0.) {
            c.shadows = Some(mesh::Shadows::new(
                bg.is_stage().then_some(bg == Backdrop::Blocky),
            ));
        }
    }

    pub(super) fn draw(&self, c: &mut Canvas, idx: usize, id: &str) -> Result<()> {
        let Some((_, lamp)) = self.0.iter().find(|(index, _)| *index == idx) else {
            return Ok(());
        };
        let (x0, y0, x1, y1) = lamp.bounds(c);
        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }
        let geometry = &c.geometry;
        let stage = c.stage;
        let eye = c.eye();
        let horizon = c.project(Vec3::ZERO).z;
        let shadows = c.shadows.as_ref().filter(|_| lamp.shadow > 0.);
        let opacity = c.opacity;
        let invert = c.invert;
        // Parallel workers borrow only slices. No shared mutable buffer,
        // per-light image, or change to the accumulation order of a pixel.
        let mask = c.mask.as_ref().map(canvas::Mask::borrow);
        let w = c.w;
        let shade_row = |row: usize, out: &mut [Vec4], mut matte: Option<&mut [f32]>| {
            let start = (y0 + row) * w;
            for (x, pixel) in out.iter_mut().enumerate().take(x1).skip(x0) {
                let i = start + x;
                let weight = match &mask {
                    None => opacity,
                    Some(m) if invert => opacity * (1. - m.value(i)),
                    Some(m) => opacity * m.value(i),
                };
                if weight <= 0. {
                    continue;
                }
                let mut value = Vec3::ZERO;
                let mut behind = 1.;
                for (hit, material) in geometry.studio(i) {
                    value += lamp.shade(hit.p, hit.n, eye, material, shadows) * hit.coverage;
                    behind -= hit.coverage;
                }
                if let Some(s) = stage
                    && behind > 0.
                {
                    // Keep the infinite stage floor fading into darkness. This
                    // is a property of the backdrop, never of an imported prop.
                    if s.object[i] == 0 {
                        behind *= smooth(horizon + 10., horizon + 1., s.depth[i]);
                    }
                    if behind > 0. {
                        let p = Vec3::from_array(s.world[i]);
                        let n = Vec3::from_array(s.normal[i]);
                        value +=
                            lamp.shade(p, n, eye, &shade::STAGE[s.object[i] as usize], shadows)
                                * behind;
                    }
                }
                if value.max_element() > 0. {
                    let added = value * lamp.energy * weight;
                    *pixel += added.extend(0.);
                    if let Some(m) = &mut matte {
                        m[x] = added.max_element().min(1.);
                    }
                }
            }
        };
        let rows = y0 * w..y1 * w;
        let pixels = &mut c.pix[rows.clone()];
        let chunk = 8192_usize.div_ceil(x1 - x0);
        if let Some(matte) = &mut c.matte {
            pixels
                .par_chunks_mut(w)
                .zip(matte[rows].par_chunks_mut(w))
                .enumerate()
                .with_min_len(chunk)
                .for_each(|(row, (out, m))| shade_row(row, out, Some(m)));
        } else {
            pixels
                .par_chunks_mut(w)
                .enumerate()
                .with_min_len(chunk)
                .for_each(|(row, out)| shade_row(row, out, None));
        }
        if shadows.is_some_and(mesh::Shadows::over_budget) {
            return Err(format!(
                "{id}: shadow work limit exceeded. Reduce caster complexity, range or shadowed lights"
            ));
        }
        Ok(())
    }
}

// Polynomial fits to Planck radiance integrated against the CIE 1931 2°
// observer (CIE 018:2019, DOI 10.25039/CIE.DS.xvudnb9b), transformed to
// linear Rec.709, white balanced to 6500 K and peak normalized. Absolute
// linear RGB fit error below .001 over 1800..12000 K.
fn temperature(k: f32) -> Vec3 {
    let poly =
        |x: f32, [a, b, c, d, e]: [f32; 5]| 1. + x * (a + x * (b + x * (c + x * (d + x * e))));
    if k < 6500. {
        let x = 1. - k / 6500.;
        vec3(
            1.,
            poly(x, [-0.568723, -0.514332, 0.005339, -0.771535, 0.553485]),
            poly(x, [-1.50097, -0.382316, -0.356411, 1.631736, -0.164371]).max(0.),
        )
    } else {
        let x = 1. - 6500. / k;
        vec3(
            poly(x, [-1.493904, 1.2328, -0.63138, 0.258218, -0.074814]),
            poly(x, [-0.921985, 0.49022, -0.160055, 0.077465, -0.024989]),
            1.,
        )
    }
}
