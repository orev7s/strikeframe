#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

mod math;
mod parser;

use math::{Op, finite};
use std::sync::Arc;

// Registers 0..4 are the inputs. Each subsequent register holds one result.
// Byte indices keep instructions compact and make every register access safe.
const INPUTS: usize = 4;
const REGISTERS: usize = u8::MAX as usize + 1;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Instruction {
    op: Op,
    args: [u8; 4],
}

/// An immutable field. Cloning shares the compiled instructions across workers.
#[derive(Clone, Debug)]
pub struct Program {
    code: Arc<[Instruction]>,
    output: u8,
}

impl Program {
    /// Compile one scalar expression. Errors include a one-based line and column.
    pub fn parse(source: &str) -> Result<Self, String> {
        parser::compile(source)
    }

    /// Evaluate a sample with no allocation. The result is finite and unclamped.
    ///
    /// Typically `x` and `y` range from -1 to 1 with positive Y up and `t`
    /// ranges from 0 to 1. Keep `seed` constant across a shot for coherent noise.
    #[inline]
    pub fn eval(&self, x: f32, y: f32, t: f32, seed: f32) -> f32 {
        self.eval_lanes([x], [y], t, seed)[0]
    }

    /// Evaluate eight independent samples at the same time and seed. Each
    /// output is equivalent to `eval(x[i], y[i], t, seed)`.
    pub fn eval8(&self, x: [f32; 8], y: [f32; 8], t: f32, seed: f32) -> [f32; 8] {
        self.eval_lanes(x, y, t, seed)
    }

    fn eval_lanes<const N: usize>(&self, x: [f32; N], y: [f32; N], t: f32, seed: f32) -> [f32; N] {
        let mut values = [[0.0; N]; REGISTERS];
        let seed = finite(seed);
        values[..INPUTS].copy_from_slice(&[
            x.map(finite),
            y.map(finite),
            [finite(t); N],
            [seed; N],
        ]);
        for (i, inst) in self.code.iter().enumerate() {
            let args = inst.args.map(|reg| &values[reg as usize]);
            values[INPUTS + i] = inst.op.apply_lanes(args, seed);
        }
        values[self.output as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_constants_and_shares_computed_values() {
        let constant = Program::parse("cos(pi)+sqrt(4)").unwrap();
        assert_eq!(constant.code.len(), 1);
        assert_eq!(constant.code[0].op, Op::Constant(1.0));
        let repeated = Program::parse("fbm(x,y)*fbm(x,y)+length(x,y)*r").unwrap();
        assert_eq!(repeated.code.len(), 5);
        assert_eq!(repeated.code[0].op, Op::Fbm);
        assert_eq!(repeated.code[2].op, Op::Length);
    }
}
