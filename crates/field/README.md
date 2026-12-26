# Strikeframe fields

A field turns coordinates and time into one brightness or coverage value.
Compile it once and share the immutable `Program` between render workers.
Evaluation uses a fixed stack register array and allocates nothing. The array
occupies 1 KiB for one sample or 8 KiB for eight simultaneous samples.

```rust
use strike_field::Program;

let wave = Program::parse("exp(-75*abs(r-.8*t))")?;
let brightness = wave.eval(0.4, 0.0, 0.5, 17.0);
assert_eq!(brightness, 1.0);
# Ok::<(), String>(())
```

- `Program::parse(source: &str) -> Result<Program, String>` folds constant math
  and reuses repeated terms. Errors give a one-based line and column and a
  zero-based byte offset.
- `Program::eval(&self, x: f32, y: f32, t: f32, seed: f32) -> f32` returns a
  finite scalar. Values above one can feed glow. Use `saturate` for coverage.
  Non-finite inputs or individual math results become zero.
- `Program::eval8(&self, x: [f32; 8], y: [f32; 8], t: f32, seed: f32)`
  returns eight independent values in sample order. The renderer groups visible
  pixels so it dispatches each instruction once for the group.

## Scene controls

A field defaults to a camera-facing square with half-width `radius`. Use
`plane=ground pos=foot` for local X/Z axes on the floor at the target, or
`plane=vertical` for world X/Y. The chosen plane passes through `pos`.
Rotation in degrees and optional `bounds=xmin,ymin,xmax,ymax` use local
coordinates. Bounds clip sampling without stretching the expression. Each
minimum must be less than its maximum within the default `-1,-1,1,1`.
Leave some space for any soft edge or moving highlight.

The renderer clamps the scalar to 0..128. Up to 1, it sets coverage and,
if an `accent` is given, blends from `color` to `accent` in linear light.
Values above 1 amplify the final tint at full coverage. Without an accent
the tint stays at `color`. This example paints a narrow band on the floor.

```fx
field pulse pos=foot plane=ground radius=2 bounds=-1,-.25,1,.25 color=#189 accent=#ffd expr="smoothstep(.24,0,abs(y))*smoothstep(.94,.48,abs(x))*exp(-9*abs(x+1-2*t))"
```

## Expression reference

Use centered coordinates from −1 to 1, with positive Y up. Time `t` runs from
0 to 1. The derived variables are `r = length(x,y)` and `a = atan2(y,x)` in
radians. The angle at the origin is zero. Keep `seed` fixed across frames.

| Family | Syntax and behavior |
| --- | --- |
| Numbers | `pi`, `tau`, decimals and scientific notation such as `.5` and `1e-3` |
| Arithmetic | Parentheses, unary `+` and `-`, binary `+ - * / % ^`. Power associates right and binds before unary minus. |
| Trigonometry | `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2(y,x)` |
| Scalar math | `abs`, `sign`, `floor`, `ceil`, `round`, `sqrt`, `exp`, `exp2`, natural `log`, `log2`, `pow(x,n)`, `min(x,y)`, `max(x,y)` |
| Repetition | `fract(x) = x-floor(x)`. The `%` remainder takes the dividend's sign. `mod(x,y)` uses floor division. |
| Ranges | `clamp(x,lo,hi)` accepts bounds in either order. `saturate(x)` clamps to `[0,1]`. `mix(a,b,u)` linearly interpolates or extrapolates. |
| Edges | `step(edge,x)` is one when `x >= edge`. `smoothstep(lo,hi,x)` uses a cubic ramp. Swap edges for a descending ramp. Equal edges give a step. |
| Texture | Seeded `noise(x,y)` interpolates lattice values. `fbm(x,y)` layers five rotated octaves. Both return values in `[0,1]`. |
| Shapes | `length(x,y)` is Euclidean distance. `circle(x,y,radius)` and `box(x,y,halfWidth,halfHeight)` give signed distances, negative inside. |

The parser accepts a single expression of up to 4096 UTF-8 bytes, 512 terms,
48 parsing levels and 252 compiled instructions including literals. It has
no loops, assignments, scripts or external calls.

## Animated examples

**Shockwave.** A rough expanding rim flares at mid-shot and fades at both ends.

```text
1.35*exp(-40*abs(r-.08-.76*t-.20*(fbm(5*x+t,5*y-t)-.5)))*saturate(sin(pi*t))^.45
```

**Vortex.** Six curved blades turn through one blade spacing for a seamless loop.

```text
mix(1,(.5+.5*cos(6*a-11*r+tau*t))^7,smoothstep(.01,.14,r))*smoothstep(.92,.22,r)
```

**Arc.** A pulse travels left to right along a flickering filament.

```text
exp(-43*abs(y-.22*sin(4*x-tau*t)-.35*(fbm(5*x,2*t)-.5)))*smoothstep(.98,.65,abs(x))*(.62+2*exp(-15*(x+1-2*t)^2))
```

**Plume.** Scrolling noise lifts wisps from a broad luminous base.

```text
smoothstep(.62,1.3,fbm(4*x,3*y-2.6*t)+.72*(1-length(1.8*x,.73*(y+.35))))*smoothstep(.99,.62,length(x*1.3,y))
```
