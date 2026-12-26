use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Op {
    Constant(f32),
    Neg,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Abs,
    Sign,
    Floor,
    Ceil,
    Round,
    Fract,
    Mod,
    Exp,
    Exp2,
    Log,
    Log2,
    Sqrt,
    Min,
    Max,
    Clamp,
    Saturate,
    Mix,
    Step,
    Smoothstep,
    Noise,
    Fbm,
    Length,
    Circle,
    Box,
}

pub(super) fn finite(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

impl Op {
    pub(super) fn function(name: &str) -> Option<(Self, usize)> {
        use Op::*;
        Some(match name {
            "sin" => (Sin, 1),
            "cos" => (Cos, 1),
            "tan" => (Tan, 1),
            "asin" => (Asin, 1),
            "acos" => (Acos, 1),
            "atan" => (Atan, 1),
            "atan2" => (Atan2, 2),
            "abs" => (Abs, 1),
            "sign" => (Sign, 1),
            "floor" => (Floor, 1),
            "ceil" => (Ceil, 1),
            "round" => (Round, 1),
            "fract" => (Fract, 1),
            "mod" => (Mod, 2),
            "exp" => (Exp, 1),
            "exp2" => (Exp2, 1),
            "log" => (Log, 1),
            "log2" => (Log2, 1),
            "sqrt" => (Sqrt, 1),
            "pow" => (Pow, 2),
            "min" => (Min, 2),
            "max" => (Max, 2),
            "clamp" => (Clamp, 3),
            "saturate" => (Saturate, 1),
            "mix" => (Mix, 3),
            "step" => (Step, 2),
            "smoothstep" => (Smoothstep, 3),
            "noise" => (Noise, 2),
            "fbm" => (Fbm, 2),
            "length" => (Length, 2),
            "circle" => (Circle, 3),
            "box" => (Box, 4),
            _ => return None,
        })
    }

    #[inline]
    pub(super) fn apply(self, args: [f32; 4], seed: f32) -> f32 {
        let args = args.map(|v| [v]);
        self.apply_lanes(args.each_ref(), seed)[0]
    }

    // Dispatch once per instruction, with identical math for the scalar and
    // block interpreters. Only read registers an operation actually consumes.
    #[inline]
    pub(super) fn apply_lanes<const N: usize>(
        self,
        [a, b, c, d]: [&[f32; N]; 4],
        seed: f32,
    ) -> [f32; N] {
        use Op::*;
        macro_rules! lanes {
            ($($arg:ident),+ => $body:expr) => {
                std::array::from_fn(|i| {
                    $(let $arg = $arg[i];)+
                    finite($body)
                })
            };
        }
        match self {
            Constant(x) => [x; N],
            Neg => lanes!(a => -a),
            Add => lanes!(a, b => a + b),
            Sub => lanes!(a, b => a - b),
            Mul => lanes!(a, b => a * b),
            Div => lanes!(a, b => a / b),
            Rem => lanes!(a, b => a % b),
            Pow => lanes!(a, b => if b == 2.0 { a * a } else { a.powf(b) }),
            Sin => lanes!(a => a.sin()),
            Cos => lanes!(a => a.cos()),
            Tan => lanes!(a => a.tan()),
            Asin => lanes!(a => a.asin()),
            Acos => lanes!(a => a.acos()),
            Atan => lanes!(a => a.atan()),
            Atan2 => lanes!(a, b => if a == 0.0 && b == 0.0 {
                0.0
            } else if a == 0.0 && b < 0.0 {
                PI
            } else {
                a.atan2(b)
            }),
            Abs => lanes!(a => a.abs()),
            Sign => lanes!(a => if a == 0.0 { 0.0 } else { a.signum() }),
            Floor => lanes!(a => a.floor()),
            Ceil => lanes!(a => a.ceil()),
            Round => lanes!(a => a.round()),
            Fract => lanes!(a => a - a.floor()),
            Mod => lanes!(a, b => a - b * (a / b).floor()),
            Exp => lanes!(a => a.exp()),
            Exp2 => lanes!(a => a.exp2()),
            Log => lanes!(a => a.ln()),
            Log2 => lanes!(a => a.log2()),
            Sqrt => lanes!(a => a.sqrt()),
            Min => lanes!(a, b => a.min(b)),
            Max => lanes!(a, b => a.max(b)),
            Clamp => lanes!(a, b, c => a.clamp(b.min(c), b.max(c))),
            Saturate => lanes!(a => a.clamp(0.0, 1.0)),
            Mix => lanes!(a, b, c => a * (1.0 - c) + b * c),
            Step => lanes!(a, b => (b >= a) as u8 as f32),
            Smoothstep => lanes!(a, b, c => if a == b {
                (c >= a) as u8 as f32
            } else {
                let u = ((c - a) / (b - a)).clamp(0.0, 1.0);
                u * u * (3.0 - 2.0 * u)
            }),
            Noise => lanes!(a, b => noise(a, b, seed.to_bits())),
            Fbm => lanes!(a, b => fbm(a, b, seed.to_bits())),
            Length => lanes!(a, b => length(a, b)),
            Circle => lanes!(a, b, c => length(a, b) - c),
            Box => lanes!(a, b, c, d => {
                let dx = a.abs() - c;
                let dy = b.abs() - d;
                length(dx.max(0.0), dy.max(0.0)) + dx.max(dy).min(0.0)
            }),
        }
    }
}

fn length(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

// Scramble lattice coordinates with wrapping integer operations. Using the
// upper 24 bits makes every lattice value exactly representable as an f32.
fn lattice(x: u32, y: u32, seed: u32) -> f32 {
    // Rotate one axis before XOR to avoid matching values at (x,y) and (-x,-y).
    let mut h = x.wrapping_mul(0x9e37_79b1)
        ^ y.wrapping_mul(0x85eb_ca77).rotate_left(13)
        ^ seed
        ^ 0x67b9_3d45;
    h ^= h >> 16;
    h = h.wrapping_mul(0x21f0_aaad);
    h ^= h >> 15;
    h = h.wrapping_mul(0x735a_2d97);
    h ^= h >> 15;
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

fn noise(x: f32, y: f32, seed: u32) -> f32 {
    fn fade(u: f32) -> f32 {
        u * u * u * (u * (u * 6.0 - 15.0) + 10.0)
    }
    let ix = x.floor() as i32 as u32;
    let iy = y.floor() as i32 as u32;
    let u = fade(x - x.floor());
    let v = fade(y - y.floor());
    let row = |j| {
        let left = lattice(ix, j, seed);
        let right = lattice(ix.wrapping_add(1), j, seed);
        left + (right - left) * u
    };
    let bottom = row(iy);
    (bottom + (row(iy.wrapping_add(1)) - bottom) * v).clamp(0.0, 1.0)
}

fn fbm(mut x: f32, mut y: f32, seed: u32) -> f32 {
    // Rotate and offset each octave to keep the grids from lining up.
    let mut sum = 0.0;
    let mut weight = 16.0;
    for _ in 0..5 {
        sum += noise(x, y, seed) * weight;
        (x, y) = (1.6 * x - 1.2 * y + 17.3, 1.2 * x + 1.6 * y + 8.9);
        weight *= 0.5;
    }
    sum / 31.0
}
