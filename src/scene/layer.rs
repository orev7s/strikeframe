use super::values::{Track, bounded, color, point, uint};
use super::{LightType, Result, Row, StudioLight};
use glam::Vec3;
use std::collections::HashMap;
use strike_field::Program;

macro_rules! visuals {
    ($($variant:ident:$name:literal,$description:literal,$keys:literal;)+) => {
        #[derive(Debug,Copy,Clone,PartialEq,Eq)]
        pub enum Kind { $($variant,)+ }
        pub const VISUALS:&[(&str,&str,&str)] = &[$(($name,$description,$keys),)+];
        impl Kind {
            pub fn parse(s:&str)->Result<Self>{match s {$($name=>Ok(Self::$variant),)+
                _=>Err(format!("unknown visual '{s}'. Run fx spec for kinds"))}}
            pub fn name(self)->&'static str{match self { $(Self::$variant=>$name,)+ }}
            pub fn options(self)->&'static str{match self { $(Self::$variant=>$keys,)+ }}
        }
    }
}
visuals! {
    Slash:"slash","Sweeping 3D cutting ribbon with filament edges","to width bend sway sweep count jitter";
    Trail:"trail","Tapered motion trail along a quadratic arc","to width bend sway sweep count jitter";
    Beam:"beam","Concentrated beam with twisting tendrils","to width bend sway sweep count jitter speed";
    Bolt:"bolt","Branching, animated electric discharge","to width sweep count jitter speed";
    Cracks:"cracks","Radial ground fractures with branching seams","width count jitter";
    Sparks:"sparks","Incandescent ballistic streaks","count width speed gravity drag bounce spread direction";
    Shards:"shards","Tumbling crystalline fragments","count width speed gravity drag bounce spread direction";
    Dust:"dust","Drifting soft dust puffs","count width speed gravity drag bounce spread direction";
    Vortex:"vortex","Spiralling particles and fine trails","count width speed bend";
    Flash:"flash","Fast contact flare with tapered rays","count width";
    Halo:"halo","Soft radial aura with a sustained core","";
    Rays:"rays","Directional radial speed lines","count width spread";
    Wave:"wave","Expanding shock front on the ground or in the air","width plane jitter";
    Ring:"ring","Annular stroke in a selectable plane","width plane";
    Seal:"seal","Layered rotating geometric sigil","width plane speed count";
    Orb:"orb","Plasma sphere with a hot turbulent rim","width speed";
    Portal:"portal","Folding vortex with a dark core and lens distortion","width speed warp";
    Warp:"warp","Radial refraction of all previous layers","width warp";
    Fire:"fire","Buoyant hot fluid","wind turbulence grid";
    Smoke:"smoke","Swirling smoke plume","wind turbulence grid";
    Ink:"ink","Fluid ink diffusion","wind turbulence grid";
    Field:"field","Bounded mathematical shader, x and y in -1..1","expr plane bounds";
    Sprite:"sprite","PNG image billboard with tint and optional dissolve","path dissolve";
    Mesh:"mesh","Depth-tested GLB with rigid animation or OBJ with surface sparks","path clip rate pitch roll rim count speed gravity width";
    Light:"light","Contact spill or a point, spot, sun or area light on real surfaces","type to aim_x aim_y aim_z range falloff size cone feather kelvin diffuse specular shadow softness";
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Blend {
    Add,
    Over,
    Screen,
    Multiply,
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Plane {
    Ground,
    Face,
    Vertical,
}

fn field_bounds(s: &str) -> Result<[f32; 4]> {
    let mut parts = s.split(',');
    let mut bounds = [0.; 4];
    let format = "bounds needs xmin,ymin,xmax,ymax in -1..1";
    for value in &mut bounds {
        *value = bounded("bounds", parts.next().ok_or(format)?, -1., 1.)?;
    }
    if parts.next().is_some() {
        return Err(format.into());
    }
    if bounds[0] >= bounds[2] || bounds[1] >= bounds[3] {
        return Err("bounds needs xmin < xmax and ymin < ymax".into());
    }
    Ok(bounds)
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub id: String,
    pub kind: Kind,
    /// None preserves the original contact-light envelope and shading path.
    pub light: Option<Box<StudioLight>>,
    pub start: f32,
    pub duration: f32,
    pub fps: u32,
    pub seed: u64,
    pub pos: Vec3,
    pub to: Vec3,
    pub direction: Vec3,
    pub tint: Vec3,
    pub accent: Vec3,
    pub blend: Blend,
    pub plane: Plane,
    pub grid: usize,
    pub program: Option<Program>,
    /// Local field clip in xmin,ymin,xmax,ymax order. Does not remap x or y.
    pub bounds: [f32; 4],
    pub path: Option<String>,
    pub clip: Option<String>,
    pub rate: f32,
    pub radius: Track,
    pub width: Track,
    pub power: Track,
    pub opacity: Track,
    pub angle: Track,
    pub pitch: Track,
    pub roll: Track,
    pub rim: Track,
    pub offset: [Track; 3],
    pub count: usize,
    pub bend: f32,
    pub sway: f32,
    pub sweep: f32,
    pub speed: f32,
    pub gravity: f32,
    pub drag: f32,
    pub bounce: f32,
    pub spread: f32,
    pub jitter: f32,
    pub warp: f32,
    pub wind: f32,
    pub turbulence: f32,
    pub spill: f32,
    pub dissolve: Track,
    pub force: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub mask: Option<String>,
    pub visible: bool,
    pub bias: f32,
}

pub const COMMON: &str = "at dur pos from color accent seed power opacity radius angle x y z blend spill force fade_in fade_out mask mute bias";

impl Kind {
    /// Explain shared controls that cannot affect this visual.
    pub fn unused_option(self, key: &str) -> Option<&'static str> {
        use Kind::*;
        match (self, key) {
            (Fire | Smoke | Ink | Light, "accent") => Some("use color for the tint"),
            (Warp, "accent") => Some("warp refracts existing colors"),
            (Ring, "angle") => Some("use plane to orient a circular ring"),
            (Halo | Warp, "angle") => Some("this effect is radially symmetric"),
            _ => None,
        }
    }
}

impl Layer {
    pub fn parse(
        row: &Row,
        start: f32,
        duration: f32,
        seed: u64,
        points: &HashMap<String, Vec3>,
    ) -> Result<Self> {
        Self::parse_at_fps(row, start, duration, seed, points, 60)
    }
    pub(super) fn parse_at_fps(
        row: &Row,
        start: f32,
        duration: f32,
        seed: u64,
        points: &HashMap<String, Vec3>,
        fps: u32,
    ) -> Result<Self> {
        use Kind::*;
        let kind = Kind::parse(&row.kind)?;
        let keys: Vec<_> = COMMON
            .split_whitespace()
            .chain(kind.options().split_whitespace())
            .collect();
        row.keys(&keys)?;
        for key in row.args.keys() {
            if let Some(reason) = kind.unused_option(key) {
                return Err(format!("{} does not support {key} ({reason})", row.kind));
            }
        }
        let light = if kind == Light {
            StudioLight::parse(row)?
        } else {
            None
        };
        let sun = light.as_ref().is_some_and(|s| s.kind == LightType::Sun);
        let arc = matches!(kind, Slash | Trail | Beam | Bolt);
        let ground = matches!(kind, Cracks | Wave | Seal | Fire | Smoke);
        let from = if arc {
            "actor"
        } else if light.is_some() {
            "2,4,2"
        } else if kind == Mesh {
            "center"
        } else if ground {
            "foot"
        } else {
            "target"
        };
        if row.value("pos").is_some() && row.value("from").is_some() {
            return Err("use either pos or from".into());
        }
        let pos = point(row.arg("from", row.arg("pos", from)), points)?;
        let to = point(row.arg("to", "target"), points)?;
        if arc && (pos - to).length() < 0.0001 {
            return Err("from and to must differ".into());
        }
        let direction = point(row.arg("direction", "0,1,0"), points)?.normalize_or_zero();
        if direction == Vec3::ZERO {
            return Err("direction must be nonzero".into());
        }
        let default = match kind {
            Light if light.is_some() => "ffffff",
            Fire | Field | Sprite | Mesh => "ffffff",
            Smoke => "9da6b3",
            Ink => "411778",
            Sparks | Flash | Cracks => "ff9239",
            Shards | Wave => "73dfff",
            Bolt | Orb | Beam | Portal => "659eff",
            Slash | Trail => "ff234a",
            Dust => "ffe7c6",
            _ => "ffc078",
        };
        let accent = match kind {
            Field => row.arg("color", default),
            Slash | Trail | Sparks | Flash => "ffde74",
            _ => "fffaff",
        };
        let (radius, width, count) = match kind {
            Slash => (1., 0.42, 7),
            Trail => (1., 0.12, 3),
            Beam => (1., 0.15, 4),
            Bolt => (1., 0.055, 8),
            Sparks => (1., 0.024, 125),
            Shards => (1., 0.19, 34),
            Dust => (1., 0.26, 26),
            Vortex => (1.6, 0.025, 110),
            Flash => (1.2, 0.055, 12),
            Halo => (1., 0.1, 0),
            Rays => (2.7, 0.02, 64),
            Cracks => (2.3, 0.034, 10),
            Wave => (2.4, 0.095, 0),
            Ring => (1.2, 0.045, 0),
            Seal => (1.6, 0.024, 12),
            Orb | Portal => (1.2, 0.12, 0),
            Warp => (2., 0.35, 0),
            Fire | Smoke | Ink => (2., 0.1, 0),
            Sprite | Field => (1., 0.1, 0),
            Mesh => (1., 0.022, 0),
            Light => (2.6, 0.1, 0),
        };
        let count_limit = match kind {
            Sparks | Dust | Shards | Vortex | Mesh => 20000,
            Rays | Flash => 1024,
            _ => 96,
        };
        let count = if let Some(s) = row.value("count") {
            uint("count", s, 0, count_limit)? as usize
        } else {
            count
        };
        let blend = match row.arg(
            "blend",
            if matches!(kind, Ink | Smoke | Sprite | Shards | Dust | Portal | Mesh) {
                "over"
            } else {
                "add"
            },
        ) {
            "add" => Blend::Add,
            "over" => Blend::Over,
            "screen" => Blend::Screen,
            "multiply" => Blend::Multiply,
            _ => return Err("blend must be add, over, screen or multiply".to_owned()),
        };
        let plane = match row.arg("plane", if ground { "ground" } else { "face" }) {
            "ground" => Plane::Ground,
            "face" => Plane::Face,
            "vertical" => Plane::Vertical,
            _ => return Err("plane must be ground, face or vertical".to_owned()),
        };
        let program = if kind == Field {
            Some(
                Program::parse(row.value("expr").ok_or("field needs expr=\"...\"")?)
                    .map_err(|e| format!("expr: {e}"))?,
            )
        } else {
            None
        };
        let path = if kind == Mesh {
            if blend != Blend::Over {
                return Err("mesh surfaces require blend=over".into());
            }
            if let Some(mask) = row.value("mask")
                && !matches!(
                    mask.strip_prefix('!').unwrap_or(mask),
                    "actor" | "target" | "floor" | "cast"
                )
            {
                return Err("mesh geometry is drawn first. Use a stage mask, or mask another effect by this mesh".into());
            }
            let name = row.value("path").ok_or("mesh needs path to GLB or OBJ")?;
            let ext = std::path::Path::new(name)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if !ext.eq_ignore_ascii_case("glb") && !ext.eq_ignore_ascii_case("obj") {
                return Err("mesh path must end in .glb or .obj".into());
            }
            Some(name.to_owned())
        } else if kind == Sprite {
            Some(
                row.value("path")
                    .filter(|s| !s.trim().is_empty())
                    .ok_or("sprite needs path to PNG")?
                    .to_string(),
            )
        } else {
            None
        };
        let time = |k| -> Result<f32> {
            match row.value(k) {
                Some(v) => super::seconds(v, fps),
                None => Ok(0.),
            }
        };
        let fade_in = time("fade_in")?;
        let fade_out = time("fade_out")?;
        if fade_in < 0. || fade_out < 0. {
            return Err("fades cannot be negative".into());
        }
        let mut offsets = Vec::new();
        for key in ["x", "y", "z"] {
            offsets.push(Track::from(row, key, 0., -256., 256.)?);
        }
        let offset = offsets.try_into().unwrap();
        if let Some(s) = &light {
            s.validate_aim(row, pos, to, &offset)?;
        }
        let speed = match kind {
            Sparks => 9.,
            Shards => 5.4,
            Mesh => 3.,
            Dust => 3.,
            Bolt => 20.,
            _ => 1.,
        };
        let sweep = match kind {
            Beam => 0.11,
            Bolt => 0.06,
            _ => 0.42,
        };
        let gravity = match kind {
            Sparks | Shards => 12.,
            Dust => 0.7,
            Mesh => 2.,
            _ => 0.,
        };
        let spill = match kind {
            Flash => 1.5,
            Light => 1.,
            Bolt | Beam | Fire | Slash | Orb => 0.65,
            Wave | Portal | Ring | Trail | Seal => 0.26,
            _ => 0.,
        };
        Ok(Self {
            id: row.id.clone(),
            kind,
            light,
            start,
            duration,
            fps,
            seed,
            pos,
            to,
            direction,
            tint: color(row.arg("color", default))?,
            accent: color(row.arg("accent", accent))?,
            blend,
            plane,
            grid: uint("grid", row.arg("grid", "128"), 32, 256)? as usize,
            program,
            bounds: row
                .value("bounds")
                .map(field_bounds)
                .transpose()?
                .unwrap_or([-1., -1., 1., 1.]),
            path,
            clip: row.value("clip").map(str::to_owned),
            rate: row.val("rate", 1., 0.125, 8.)?,
            radius: Track::from(row, "radius", radius, 0., 64.)?,
            width: Track::from(row, "width", width, 0., 12.)?,
            power: Track::from(row, "power", 1., 0., 64.)?,
            opacity: Track::from(row, "opacity", 1., 0., 1.)?,
            angle: if sun {
                Track::from(row, "angle", 0.53, 0., 45.)?
            } else {
                Track::from(row, "angle", 0., -36000., 36000.)?
            },
            pitch: Track::from(row, "pitch", 0., -36000., 36000.)?,
            roll: Track::from(row, "roll", 0., -36000., 36000.)?,
            rim: Track::from(row, "rim", 0., 0., 64.)?,
            offset,
            count,
            bend: row.val(
                "bend",
                if matches!(kind, Slash | Vortex) {
                    1.85
                } else {
                    0.
                },
                -40.,
                40.,
            )?,
            sway: row.val("sway", 0., -40., 40.)?,
            sweep: row.val("sweep", sweep, 0.01, 1.)?,
            speed: row.val("speed", speed, 0., 240.)?,
            gravity: row.val("gravity", gravity, -100., 100.)?,
            drag: row.val("drag", 1.8, 0., 48.)?,
            bounce: row.val("bounce", 0.38, 0., 1.)?,
            spread: row
                .val("spread", if kind == Rays { 180. } else { 114. }, 0., 180.)?
                .to_radians(),
            jitter: row.val("jitter", if kind == Bolt { 0.15 } else { 0.06 }, 0., 4.)?,
            warp: row.val("warp", 0.12, -2., 2.)?,
            wind: row.val("wind", 0., -1., 1.)?,
            turbulence: row.val("turbulence", 1., 0., 3.)?,
            spill: row.val("spill", spill, 0., 32.)?,
            dissolve: Track::from(row, "dissolve", 0., 0., 1.)?,
            force: row.val("force", 1., 0., 4.)?,
            fade_in,
            fade_out,
            bias: row.val(
                "bias",
                match kind {
                    Field if plane != Plane::Face => 0.025,
                    Flash | Rays | Halo | Portal | Orb | Field | Sprite => 0.62,
                    Slash | Trail | Bolt | Beam => 0.16,
                    Mesh => 0.,
                    _ => 0.025,
                },
                -32.,
                32.,
            )?,
            mask: row.value("mask").map(str::to_string),
            visible: !super::values::boolean(row.arg("mute", "false"))?,
        })
    }
    pub(crate) fn mesh_time(&self, time: f32) -> (f32, f32) {
        if self.start == 0. && self.rate == 1. {
            return (time, 0.);
        }
        let seconds = super::values::add_offset(time, -self.start, self.fps) * self.rate;
        let roundoff = f32::EPSILON * (time.abs() + self.start.abs()) * self.rate;
        (seconds, roundoff)
    }

    /// Resolve the same selector during preflight and per-frame asset refresh.
    pub fn mesh_clip<'a>(
        &self,
        names: impl ExactSizeIterator<Item = Option<&'a str>>,
    ) -> Result<Option<usize>> {
        let n = names.len();
        let index = match self.clip.as_deref() {
            None => (n > 0).then_some(0),
            Some("off") => None,
            Some(s) => {
                let i = if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
                    s.parse::<usize>().ok().filter(|&i| i < n)
                } else {
                    let mut found = names.enumerate().filter(|(_, name)| *name == Some(s));
                    let first = found.next().map(|(i, _)| i);
                    if found.next().is_some() {
                        return Err(format!(
                            "ambiguous clip '{s}'. Use a zero-based index from fx asset-info PATH"
                        ));
                    }
                    first
                };
                Some(i.ok_or_else(|| format!("unknown clip '{s}' ({n} clips). Use fx asset-info PATH for names and zero-based indices, or clip=off"))?)
            }
        };
        if index.is_none() && self.rate != 1. {
            return Err("rate needs an active GLB clip. Remove rate for a static mesh".into());
        }
        Ok(index)
    }

    pub fn end(&self) -> f32 {
        super::values::add_offset(self.start, self.duration, self.fps)
    }
    pub fn peak(&self) -> f32 {
        use Kind::*;
        self.start
            + self.duration
                * match self.kind {
                    Light if self.light.is_some() => 0.5,
                    Flash | Light => 0.06,
                    Slash | Trail | Beam | Bolt => self.sweep.min(0.99),
                    Wave | Sparks | Rays | Shards | Cracks => 0.22,
                    _ => 0.5,
                }
    }
}
