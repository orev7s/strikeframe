# strike-stage

A native CPU renderer for the fixed Strikeframe studio. The scene is generated from analytic geometry and light sources. It needs no assets, window, GPU, or external process.

```rust
use strike_stage::{Camera, TARGET};

let camera = Camera::new(900, 600, false);
let stage = camera.render(false);
let [x, y, depth] = camera.project([TARGET[0], 1.0, 0.0]);
let i = y.floor() as usize * 900 + x.floor() as usize;
assert!(stage.depth[i] < depth);
```

Use `Camera::new(width, height, reverse)` to select the view. Call `render(blocky)` once per setup and reuse the resulting `Stage` for every frame. Pass `false` for both flags to get the front view with upright capsules. The alternate rig uses six beveled boxes.

- Y points up. The foot anchors `ACTOR` and `TARGET` sit at x = 1.7 and −1.7 on the floor. Both figures are two units tall.
- `project([x, y, z])` returns continuous pixel x and y from the top left plus signed linear view depth. Discard nonpositive depths. Smaller positive depths are nearer. Pixel centers are at half integers.
- `right()`, `up()`, and `forward()` return world-space unit vectors. `pixels_per_unit(depth)` gives the scale of a camera-facing billboard.
- Each public buffer uses index `row * width + column`. Copy `rgb` as a linear RGB base layer. `world`, `normal`, `depth`, and `object` describe the center ray. Surface IDs are 0 for the floor, 1 for the white actor, and 2 for the gray target. Silhouette coverage is filtered in color only.

From the repository root, run `cargo run --release --manifest-path crates/stage/Cargo.toml --example capture` to save PNGs under `.work/stage` and print CPU timings.
