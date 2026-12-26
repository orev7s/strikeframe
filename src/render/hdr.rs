//! Pre-display scene-linear output. Retain only the current frame and the
//! usual camera, assets and simulation state when traversing a sequence.
use super::{Backdrop, Plate, Resources, Result, Scene, Vec4, View, post};

/// Row-major, top left first. Add base and bloom componentwise for beauty.
pub struct HdrFrame {
    /// Premultiplied Rec.709 RGB, including emission, with opacity in A.
    pub base: Vec<Vec4>,
    /// The renderer's additive bloom. Alpha is always zero.
    pub bloom: Vec<Vec4>,
}

/// A fixed view of one scene, with no display transform or plate conversion.
pub struct HdrRenderer<'a> {
    scene: &'a Scene,
    view: View,
    plate: Plate,
    resources: Resources,
}

impl<'a> HdrRenderer<'a> {
    pub fn new(scene: &'a Scene, view: View) -> Result<Self> {
        view.validate()?;
        if view.bg == Backdrop::Plate {
            return Err("PNG plates composite in display space. Use --transparent for unplaced HDR effects and composite the plate separately".into());
        }
        if !(1..=240).contains(&scene.fps) {
            return Err("fps must be 1..240".into());
        }
        Ok(Self {
            scene,
            view,
            plate: Plate::linear(view),
            resources: Resources::default(),
        })
    }

    pub fn frame(&mut self, time: f32) -> Result<HdrFrame> {
        if !(0.0..=self.scene.duration).contains(&time) {
            return Err(format!(
                "time must be between 0 and {}s",
                self.scene.duration
            ));
        }
        let pixels = self
            .resources
            .expose(self.scene, time, self.view, &self.plate)?;
        let mut bloom = vec![Vec4::ZERO; self.plate.colors.len()];
        let base = if let Some(pixels) = pixels {
            if self.scene.bloom > 0. {
                post::bloom(&mut bloom, &self.plate, self.scene.bloom, Some(&pixels));
            }
            pixels
        } else {
            self.plate.colors.clone()
        };
        Ok(HdrFrame { base, bloom })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{render::Engine, scene::Document};
    use std::path::Path;

    fn scene(text: &str) -> Scene {
        Scene::compile(&Document::parse(text).unwrap(), Path::new(".")).unwrap()
    }

    #[test]
    fn linear_samples_preserve_opacity_and_additive_light() {
        let s = scene(
            "scene test size=83x49 bg=clear fps=24 dur=1s bloom=0
            field panel pos=center radius=8 at=6f dur=3f expr=1 color=80ff00 blend=over opacity=.25
            field blue pos=center radius=8 at=6f dur=3f expr=5 color=00f blend=add",
        );
        let mut v = View::new(&s);
        v.samples = 4;
        let mut r = HdrRenderer::new(&s, v).unwrap();
        assert!(r.frame(f32::NAN).is_err());
        let live = r.frame(7. / 24.).unwrap();
        let i = 24 * 83 + 41;
        let expected = Vec4::new(0.2158605 * 0.25, 0.25, 5., 0.25);
        assert!(live.base[i].abs_diff_eq(expected, 1e-6));
        assert!(live.bloom.iter().all(|&p| p == Vec4::ZERO));
        let onset = r.frame(6. / 24.).unwrap();
        assert!(onset.base[i].abs_diff_eq(expected * 0.5, 1e-6));
        assert_eq!(r.frame(1.).unwrap().base[i], Vec4::ZERO);
    }

    #[test]
    fn recombining_before_display_matches_the_png_path() {
        let s = scene(include_str!("../../examples/strike.fx"));
        for bg in [Backdrop::Stage, Backdrop::Blocky, Backdrop::Clear] {
            let v = View {
                bg,
                size: (153, 109),
                samples: 3,
                reverse: bg != Backdrop::Stage,
                ..View::new(&s)
            };
            let mut r = HdrRenderer::new(&s, v).unwrap();
            let mut engine = Engine::new();
            for t in [0., 0.47, 0.5, 0.87, s.duration] {
                let HdrFrame { mut base, bloom } = r.frame(t).unwrap();
                assert!(bloom.iter().all(|p| p.w == 0.));
                if t == 0.5 {
                    assert!(bloom.iter().any(|p| p.max_element() > 0.1));
                    if bg == Backdrop::Clear {
                        assert!(base.iter().any(|p| p.w == 0. && p.max_element() > 1.));
                    }
                }
                for (dst, glow) in base.iter_mut().zip(bloom) {
                    *dst += glow;
                }
                assert!(post::encode(&base, v.bg) == engine.frame(&s, t, v).unwrap());
            }
        }
    }
}
