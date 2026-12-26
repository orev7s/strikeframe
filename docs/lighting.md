# Light a moving mesh

[Watch Sunwing open with sound](../showcase/lighting.mp4) · [Edit the scene](../examples/lighting/sunwing.fx) · [Bring lights from Blender](blender-lights.md)

A gold spot follows the hinge. A blue disk lights the opposite wing. Turn the pool on the floor from amber to ice without touching either highlight.

From the project root or unpacked folder, use a POSIX shell with `fx` on PATH and fresh output names.

```sh
shot=examples/lighting/sunwing.fx
fx frame "$shot" -a hit -o amber.png
fx frame "$shot" -a hit -s pool.color=#52cbff -o ice.png
```

[![Two unscaled frames at one second. Default lighting on the left. On the right the wing tips turn gold and cyan and an amber spot casts a butterfly silhouette beside the gray capsule.](../showcase/lighting.png)](../showcase/lighting.png)

Both panels use the same [animated GLB](../examples/mesh/sunwing.glb), camera, exposure and pose at 1 s. The right panel is `amber.png`. To get the left, mute the six lights and restore mesh power. Frame overrides leave the scene untouched.

```sh
fx frame "$shot" -a hit -s lights_off.value=true -s wings.power=1 -o default.png
fx frame "$shot" -a hit --reverse -o back.png
fx sheet "$shot" -a 0,.5,.75,.89,hit,hit+160ms,hit+350ms,hit+600ms,end --size 384x256 -o turns.png
```

## Shape the light

1. **Start with the material.** On `mesh wings`, `power=0` removes the built-in shading, rim and emission. The painted texture, roughness, metallic response, opacity and moving geometry remain. A dark silhouette is expected until a lamp reaches it. Mute the mesh to remove it and its shadow.
2. **Light both sides.** `gold` sweeps across the hinge as `silk` moves in from the right. A red point picks out the lower panels. A masked sun holds detail in the folds and the `back` disk lights the reverse. At 890 ms a white highlight hid one painted eye. The `back.specular` curve drops to .16 through the turn to reveal it, then rises to .78 as the wings open.
3. **Place the shadow.** Only the `pool` spot casts shadows. Moving its source with `x` changes the projection. Steering `aim_x` keeps the pool around it. The high lamp uses `range=48 falloff=0` to reach the floor. `mask=!wings` keeps the bright spot off the visible wings while they still block its rays. The reverse camera sees the same shadow run out of frame.
4. **Check the timing.** The [Unfurl clip](meshes.md#time-a-blender-clip-to-an-impact) begins 800 ms before `hit`. The snap and hinge sounds land on that mark. Try `-s hit.at=1.2s` on the sheet to move the entire cue. To reproduce the clip, use `fx render "$shot" --samples 4 --shutter .42 -o flight.mp4` with FFmpeg. An `.avi` needs only `fx`.

## Aim a light with no assets

This works in an empty folder. The warm spot sweeps over the gray capsule, then cools as it moves away. `to=foot` points at the floor under that capsule. The default `to=target` points one unit higher.

```sh
fx frame - -a hit -o key.png <<'FX'
scene Cue size=540x360 dur=1.5s
mark hit 700ms
light key type=spot at=100ms dur=1.2s pos=-1,4,2 to=foot aim_x=~-2,0,3 cone=44 kelvin=~2000,2800,11000 power=~0,1.4,0 shadow=1
FX
```

The [two-light sweep](../examples/lighting/sweep.fx) adds a cool rim and sound. Change only the aim with `fx frame examples/lighting/sweep.fx -s key.aim_x=1 -o offset.png`. A curve runs from 0 to 1 over its layer’s `dur`. Values are spaced evenly unless you give `time:value` pairs. A leading `~` eases between keys.

## Find one control

```sh
fx spec groups
fx spec -k light.spot
fx spec light.aim,light.shadows,curves.light
fx check "$shot" --show pool.size,pool.cone
```

Ask about the **kind** in [reference queries](discovery.md) and edit the **layer ID**. `pool.size` is the emitter radius. Try `-s pool.cone=8` for a tighter pool on the floor.

| Task | Controls and defaults |
| --- | --- |
| Add a contact flash | A plain `light` has its own decay, `pos=target radius=2.6 color=#ffc078`. Other effects can cast similar local spill with `spill`. Both use the original shadowless lighting. |
| Hold a lamp | Set `type=point`, `spot`, `area` or `sun`. They add direct light from `at=0` for `dur=1s` by default. Use `fade_in`, `fade_out` or a power curve for fades. |
| Move or aim | `pos` or `from` defaults to `2,4,2`. Y points up. A capsule is two world units tall. Animate source offsets `x y z` separately from `aim_x aim_y aim_z` on `to`. A point radiates in every direction and has no aim. |
| Set local reach | Point, spot and area use `range=8` (0–64 world units) and `falloff=2` (0–4). Zero falloff retains the smooth range cutoff. Zero range disables the light. |
| Shape a beam | A spot uses the full `cone=50` (1–175°). `feather=.25` (0–1) fades the outer quarter of the beam. Narrowing can concentrate intensity up to 4×. |
| Broaden highlights | `size` is a radius in world units (0–16), .12 for point and spot, 1 for a one-sided area disk. A sun uses direction only and `angle=.53` (0–45° angular diameter). |
| Change color or gain | Fixed `color=#fff` multiplies animated `kelvin=6500` (1800–12000 K) in linear light. Relative `power=1` (0–64) scales with fixed `spill=1` (0–32), the square root of `force` (default 1), opacity and fades. `diffuse` and `specular` each default to 1 (0–4). |
| Cast shadows | `shadow=0` skips casting. At 1, blockers remove this lamp’s contribution. `softness=1` (0–4) scales the spread for shadows alone. Try `-s pool.softness=4` for a softer silhouette. |

## When the result surprises you

- **No light.** Lamps shade surfaces. There is no visible bulb or fog beam. Check timing, facing, masks and distance before increasing power. The source can be off camera. Keep the aim distinct from the source even between keys. A coincident animated aim fails at render time.
- **Unexpected spill.** Masks are camera stencils. `mask=floor` can include a wing in front of that part of the floor. Use `mask=wings` or `mask=!wings` after the mesh. Masks and camera clipping leave world-space blockers intact. Mesh opacity attenuates rays once per layer.
- **The floor disappeared.** `--transparent` removes stage receivers and blockers. A light alone on a clear, solid or plate background has no surface to shade. The mesh still receives light. For exact coverage use `fx layers "$shot" -a hit --transparent -o wing-hdr`. The [linear EXR base](layers.md) stores premultiplied color and opacity. Bloom is separate. A display PNG can raise alpha to represent bright light.
- **Different from Blender.** These are artistic direct lights with finite local reach, approximate circular emitters and broadened GGX highlights. There is no indirect bounce, colored transmission or photometric match. The [Blender exporter](blender-lights.md) explains the units and conversion.

## Preview and render costs

Preview at `--size 384x256` in a [session](session.md). Use `-s pool.shadow=0` to skip casting or `-s pool.softness=0` for one hard direction. Soft shadows sample a fixed disk of 24 directions. Very broad edges can show steps. `--samples` controls motion blur independently and repeats lighting for each shutter sample.

| Active lights | Shadows | 384×256 | 900×600 |
| --- | --- | ---: | ---: |
| 1 | Off | 5.9 ms | 20.0 ms |
| 1 | Hard | 13.5 ms | 36.3 ms |
| 1 | Soft | 14.8 ms | 38.6 ms |
| 12 | Off | 17.3 ms | 62.6 ms |
| 12 | One soft | 22.2 ms | 70.0 ms |
| 12 | All soft | 108.7 ms | 373.6 ms |

These are **warm engine times** for a separate lighting test on the same Sunwing GLB at 0.8 s, one shutter sample. It used one spot or three sets of spot, point, disk and sun. Each number is the median of three runs on a shared ARM64 host with four CPU workers. Each run took the median of 3–7 repeats. Times include shading, bloom and display conversion and exclude startup, parsing, PNG and disk. Coverage and geometry change the cost.

Each shutter sample allows 32 active studio lights, 16 active meshes, 500,000 faces, 9 million mesh receivers and 2 million extra edge samples. Shadowed lights share 512 million traversal work units. A guard failure reports the light that exhausted the budget. Reduce the lit area, emitter size, softness, caster complexity or resolution.
