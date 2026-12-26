use super::{INPUTS, Instruction, Op, Program, REGISTERS};
use std::f32::consts::{PI, TAU};

const MAX_BYTES: usize = 4096;
const MAX_DEPTH: usize = 48;
const MAX_TERMS: usize = 512;

// Delay materializing constants until an operation actually needs a register.
// Constant-only subexpressions then take no space in the instruction stream.
#[derive(Clone, Copy)]
enum Value {
    Literal(f32),
    Reg(u8),
}

pub(super) fn compile(source: &str) -> Result<Program, String> {
    let mut p = Parser {
        source,
        pos: 0,
        terms: 0,
        code: Vec::new(),
    };
    if source.len() > MAX_BYTES {
        return Err(p.error(0, format!("expression exceeds {MAX_BYTES} bytes")));
    }
    let result = p.expr(0, 0)?;
    if p.peek().is_some() {
        let unexpected = p.source[p.pos..].chars().next().unwrap();
        return Err(p.error(p.pos, format!("unexpected {unexpected:?} after expression")));
    }
    let output = p.register(result)?;
    Ok(Program {
        code: p.code.into(),
        output,
    })
}

struct Parser<'a> {
    source: &'a str,
    pos: usize,
    terms: usize,
    code: Vec<Instruction>,
}

impl Parser<'_> {
    fn error(&self, pos: usize, message: impl std::fmt::Display) -> String {
        let before = &self.source[..pos];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().unwrap().chars().count() + 1;
        format!("line {line}, column {column} (byte {pos}): {message}")
    }

    fn byte(&self) -> Option<u8> {
        self.source.as_bytes().get(self.pos).copied()
    }

    fn peek(&mut self) -> Option<u8> {
        while self.byte().is_some_and(|b| b.is_ascii_whitespace()) {
            self.pos += 1;
        }
        self.byte()
    }

    fn take(&mut self, ch: u8) -> bool {
        if self.peek() == Some(ch) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    // Pratt binding powers. Unary minus binds below exponentiation, so
    // -x^2 means -(x^2). Equal powers on both sides make ^ right-associative.
    fn expr(&mut self, min_power: u8, depth: usize) -> Result<Value, String> {
        let token = self.peek();
        if depth >= MAX_DEPTH {
            return Err(self.error(self.pos, "expression nested too deeply"));
        }
        self.terms += 1;
        if self.terms > MAX_TERMS {
            return Err(self.error(self.pos, format!("expression exceeds {MAX_TERMS} terms")));
        }
        let mut left = match token {
            Some(b'+' | b'-') => {
                self.pos += 1;
                let v = self.expr(5, depth + 1)?;
                if token == Some(b'-') {
                    self.emit(Op::Neg, &[v])?
                } else {
                    v
                }
            }
            Some(b'(') => {
                self.pos += 1;
                let v = self.expr(0, depth + 1)?;
                if !self.take(b')') {
                    return Err(self.error(self.pos, "expected ')' to close group"));
                }
                v
            }
            Some(b'0'..=b'9' | b'.') => self.number()?,
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'_') => self.name(depth)?,
            Some(_) => {
                let ch = self.source[self.pos..].chars().next().unwrap();
                return Err(self.error(self.pos, format!("expected expression, found {ch:?}")));
            }
            None => return Err(self.error(self.pos, "expected expression, found end of input")),
        };

        loop {
            let (op, left_power, right_power) = match self.peek() {
                Some(b'+') => (Op::Add, 1, 2),
                Some(b'-') => (Op::Sub, 1, 2),
                Some(b'*') => (Op::Mul, 3, 4),
                Some(b'/') => (Op::Div, 3, 4),
                Some(b'%') => (Op::Rem, 3, 4),
                Some(b'^') => (Op::Pow, 6, 6),
                _ => break,
            };
            if left_power < min_power {
                break;
            }
            self.pos += 1;
            let right = self.expr(right_power, depth + 1)?;
            left = self.emit(op, &[left, right])?;
        }
        Ok(left)
    }

    fn digits(&mut self) -> bool {
        let start = self.pos;
        while self.byte().is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        self.pos > start
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.pos;
        let integer = self.digits();
        if self.byte() == Some(b'.') {
            self.pos += 1;
            if !self.digits() && !integer {
                return Err(self.error(start, "expected digits after decimal point"));
            }
        }
        if matches!(self.byte(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.byte(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !self.digits() {
                return Err(self.error(self.pos, "expected digits in exponent"));
            }
        }
        let n = self.source[start..self.pos]
            .parse::<f32>()
            .map_err(|_| self.error(start, "invalid number"))?;
        if !n.is_finite() {
            return Err(self.error(start, "number out of range for f32"));
        }
        Ok(Value::Literal(n))
    }

    fn name(&mut self, depth: usize) -> Result<Value, String> {
        use Value::{Literal, Reg};
        let start = self.pos;
        while self
            .byte()
            .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            self.pos += 1;
        }
        let name = &self.source[start..self.pos];
        if !self.take(b'(') {
            return match name {
                "x" => Ok(Reg(0)),
                "y" => Ok(Reg(1)),
                "t" => Ok(Reg(2)),
                "seed" => Ok(Reg(3)),
                "r" => self.emit(Op::Length, &[Reg(0), Reg(1)]),
                "a" => self.emit(Op::Atan2, &[Reg(1), Reg(0)]),
                "pi" => Ok(Literal(PI)),
                "tau" => Ok(Literal(TAU)),
                _ if Op::function(name).is_some() => {
                    Err(self.error(self.pos, format!("expected '(' after '{name}'")))
                }
                _ => Err(self.error(start, format!("unknown variable '{name}'"))),
            };
        }

        let (op, arity) = Op::function(name)
            .ok_or_else(|| self.error(start, format!("unknown function '{name}'")))?;
        let mut args = [Literal(0.0); 4];
        let arity_error = || {
            let plural = if arity == 1 { "" } else { "s" };
            format!("'{name}' takes {arity} argument{plural}")
        };
        for (i, arg) in args[..arity].iter_mut().enumerate() {
            if i > 0 && !self.take(b',') {
                return Err(self.error(self.pos, format!("{}, expected ','", arity_error())));
            }
            if self.peek() == Some(b')') {
                return Err(self.error(self.pos, arity_error()));
            }
            *arg = self.expr(0, depth + 1)?;
        }
        if !self.take(b')') {
            return Err(self.error(self.pos, format!("{}, expected ')'", arity_error())));
        }
        self.emit(op, &args[..arity])
    }

    fn emit(&mut self, op: Op, args: &[Value]) -> Result<Value, String> {
        let mut constants = [0.0; 4];
        let mut regs = [0; 4];
        let mut fold = !matches!(op, Op::Noise | Op::Fbm);
        for (i, arg) in args.iter().enumerate() {
            match *arg {
                Value::Literal(x) => constants[i] = x,
                Value::Reg(_) => fold = false,
            }
        }
        if fold {
            return Ok(Value::Literal(op.apply(constants, 0.0)));
        }
        for (i, &arg) in args.iter().enumerate() {
            regs[i] = self.register(arg)?;
        }
        self.intern(Instruction { op, args: regs }).map(Value::Reg)
    }

    fn register(&mut self, value: Value) -> Result<u8, String> {
        match value {
            Value::Reg(i) => Ok(i),
            Value::Literal(x) => self.intern(Instruction {
                op: Op::Constant(x),
                args: [0; 4],
            }),
        }
    }

    fn intern(&mut self, inst: Instruction) -> Result<u8, String> {
        // Identical subexpressions share a register, including expensive noise.
        if let Some(i) = self.code.iter().position(|&old| old == inst) {
            return Ok((INPUTS + i) as u8);
        }
        let i = INPUTS + self.code.len();
        if i >= REGISTERS {
            let limit = REGISTERS - INPUTS;
            return Err(self.error(
                self.pos,
                format!("expression exceeds {limit} compiled instructions"),
            ));
        }
        self.code.push(inst);
        Ok(i as u8)
    }
}
