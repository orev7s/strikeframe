# strike-flow

A deterministic 2D fluid sprite with no external dependencies. Keep one `Flow` per active effect.

```rust
use strike_flow::{Config, Flow, Mode};

let mut flow = Flow::new(Config {
    mode: Mode::Smoke,
    seed: 27,
    resolution: 144,
    wind: 0.0,
    turbulence: 1.0,
    duration: 1.8,
});
let pixels: &[[f32; 4]] = flow.seek(0.7);
assert_eq!(pixels.len(), 144 * 144);
```

## Compositing

`Flow::seek(&mut self, seconds: f32)` borrows a reusable square buffer. Pixel `(x, y)` is at `y * resolution + x`, starting at the top left. RGB is straight, scene-linear, with alpha in `0..=1`. Multiply smoke or ink RGB by your tint. Fire has emissive orange and red highlights above 1. Preserve HDR through bloom and tone mapping. Multiply RGB by alpha once when compositing.

| Mode | Source UV, measured from top left | Placement for a square of side L |
| --- | --- | --- |
| Smoke and fire | (0.50, 0.85) | Put the sprite center 0.35 L above the source along the plane's up axis. |
| Ink | (0.50, 0.50) | Center the plane at the source. |

The square spans 0.5 L to either side. Plumes have 0.85 L of headroom and 0.15 L below the source. Leave the transparent margin intact. Wind moves right for positive values.

## Playback and limits

- Use 112–192 pixels per side. Memory and work scale with the square of the resolution. A 192-pixel instance uses about 7.7 MiB after all checkpoints fill. Validate large sizes before allocation. Grids smaller than 8 pixels return transparent frames.
- Wind clamps to −1 through 1 and turbulence clamps to 0 through 3. Nonfinite inputs use 0 and 1 respectively. Use a positive finite duration in seconds. Invalid durations, nonfinite times, and times at or beyond either endpoint yield transparent black.
- Duration retimes a fixed 96-step simulation. Sequential seeks advance from the last state. Eight lazy checkpoints bound a seek within previously visited time to 12 steps. Seek order does not affect results for a given build, seed and configuration.
- The solver traces midpoint trajectories through a velocity grid, transports dye and heat with bounded cubic interpolation, adds buoyancy and vorticity confinement, and projects velocity with a Jacobi pressure solve.

## Inspect the animation

Run from the repository root. The optional arguments are resolution, seed, wind, turbulence, then any number of normalized frame times.

```sh
cargo run --release --manifest-path crates/flow/Cargo.toml --example sheet -- 192 27 0 1 > flow.ppm
```

The binary PPM shows smoke, fire and ink in successive rows on black. The default columns sample 0%, 4.5%, 15%, 30%, 50%, 68%, 79%, 91% and 100% of the clip. The first and last columns are deliberately blank. Only the example applies a display curve.
