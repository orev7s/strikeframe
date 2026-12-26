//! Explicit studio light controls. An untyped light is a legacy flash.
use super::{Kind, Result, Row, Track};
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightType {
    Point,
    Spot,
    Sun,
    Area,
}

/// Additional tracks live behind one optional pointer on a layer. The position,
/// power, tint, fades, mask and (for suns) angular diameter use existing keys.
#[derive(Debug, Clone)]
pub struct StudioLight {
    pub kind: LightType,
    pub aim: [Track; 3],
    pub range: Track,
    pub falloff: Track,
    pub size: Track,
    pub cone: Track,
    pub feather: Track,
    pub kelvin: Track,
    pub diffuse: Track,
    pub specular: Track,
    pub shadow: Track,
    pub softness: Track,
}

impl StudioLight {
    pub(super) fn parse(row: &Row) -> Result<Option<Box<Self>>> {
        use LightType::*;
        let Some(name) = row.value("type") else {
            if row.value("angle").is_some() {
                return Err("light does not support angle without type=sun".into());
            }
            if let Some(k) = Kind::Light
                .options()
                .split_whitespace()
                .find(|k| row.value(k).is_some())
            {
                return Err(format!("{k} needs a light type. See fx spec light.type"));
            }
            return Ok(None);
        };
        let kind = match name {
            "point" => Point,
            "spot" => Spot,
            "sun" => Sun,
            "area" => Area,
            _ => return Err("light type must be point, spot, sun or area".into()),
        };
        for key in row.args.keys() {
            let reason = match key.as_str() {
                "radius" => "use range for local reach, size for source radius or angle on sun",
                "angle" if kind != Sun => "angle is the angular diameter of a sun",
                "cone" | "feather" if kind != Spot => "use type=spot for a cone",
                "to" | "aim_x" | "aim_y" | "aim_z" if kind == Point => {
                    "a point radiates in every direction"
                }
                "range" | "size" | "falloff" if kind == Sun => {
                    "suns are distant. Use angle for angular diameter"
                }
                "bias" => "studio lights use the visible geometry",
                "blend" if row.value(key) != Some("add") => "studio lights require blend=add",
                _ => continue,
            };
            return Err(format!(
                "light type={name} does not support {key} ({reason})"
            ));
        }
        let track = |key, default, hi| Track::from(row, key, default, 0., hi);
        let aim = |key| Track::from(row, key, 0., -256., 256.);
        Ok(Some(Box::new(Self {
            kind,
            aim: [aim("aim_x")?, aim("aim_y")?, aim("aim_z")?],
            range: track("range", 8., 64.)?,
            falloff: track("falloff", 2., 4.)?,
            size: track("size", if kind == Area { 1. } else { 0.12 }, 16.)?,
            cone: Track::from(row, "cone", 50., 1., 175.)?,
            feather: track("feather", 0.25, 1.)?,
            kelvin: Track::from(row, "kelvin", 6500., 1800., 12000.)?,
            diffuse: track("diffuse", 1., 4.)?,
            specular: track("specular", 1., 4.)?,
            shadow: track("shadow", 0., 1.)?,
            softness: track("softness", 1., 4.)?,
        })))
    }

    pub fn target(&self, to: Vec3, t: f32) -> Vec3 {
        to + Vec3::from_array(self.aim.each_ref().map(|a| a.at(t)))
    }

    pub(super) fn validate_aim(
        &self,
        row: &Row,
        pos: Vec3,
        to: Vec3,
        offsets: &[Track; 3],
    ) -> Result<()> {
        let animated = ["x", "y", "z", "aim_x", "aim_y", "aim_z"]
            .into_iter()
            .any(|key| row.value(key).is_some_and(|s| s.contains(',')));
        if self.kind != LightType::Point && !animated {
            let source = pos + Vec3::from_array(offsets.each_ref().map(|a| a.at(0.)));
            if source.distance_squared(self.target(to, 0.)) < 1e-8 {
                return Err("light position and aim must differ. Adjust pos, to or offsets".into());
            }
        }
        Ok(())
    }
}
