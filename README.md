# Strikeframe

**Design game effects and their sound in one text file.** Move a hit by three frames and the blade, sparks and impact sound move together. Run `fx` locally from a shell or a coding agent.

[![A red and gold blade trail strikes the gray target on Strikeframe’s reference stage](showcase/strike.png)](showcase/strike.mp4)

[Play with sound](showcase/strike.mp4) · [Read the scene](examples/strike.fx) · [Presets](#presets) · [Kinds](#kinds) · [Agents](#agent-workflow) · [Export](#export)

## First shot

On Linux, build from the checkout root with current stable Rust, Cargo and a system linker. Use a POSIX shell.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
```

Already have the binary? Use `./fx` from its directory or `fx` on your path. Check that `fx help` says Strikeframe. These previews run offline on the CPU without an external encoder.

```sh
fx new strike -o shot.fx
fx frame shot.fx -a hit -o hit.png
fx inspect shot.fx -o review
```

Open **`hit.png`** for the frame above. Check the windup and recovery in **`review/sheet.png`**, then listen to **`review/mix.wav`**. Use fresh output names when repeating a command.

## Change one thing

**Widen the cut. Keep the sound.** Use `-s` to try a change. Only the last command saves a new scene.

```sh
fx check shot.fx --show blade
fx compare shot.fx -s blade.width=.7 \
  -a hit-3f,hit,hit+3f -o wider
fx patch shot.fx blade.width=.7 \
  -o wide.fx
```

Open `wider/compare.png` to see both versions at the same three instants. The JSON reply reports `"audio_changed":false`. To move the entire strike three frames later at 60 fps, use `fx patch shot.fx hit.at=550ms -o late.fx`.

**Build a different hit.** The bolt travels for 18 ms so it reaches the target on the same mark as the flash and zap. The `~` eases the wave radius between two values. Pipe the scene straight into `fx`.

```sh
fx inspect - -o pulse <<'FX'
scene Pulse dur=1.5s fps=60
mark hit 500ms
bolt arc at=hit-18ms dur=300ms
flash tip at=hit radius=.42
wave echo at=hit radius=~.1,2
sfx snap zap at=hit gain_db=-6
FX
```

## Agent workflow

Start with `fx check shot.fx --ids --audio` for editable names, marks and mix levels. The [optional agent skill](skills/strikeframe/SKILL.md) covers timing, proof frames and review. No agent setup is required to use the CLI.

### Iterate in memory

Keep one process open. Each stdin command gets one JSON line on stdout, including errors. Read the reply before proceeding. Unsaved edits disappear at EOF.

```sh
fx session shot.fx <<'FX'
show knock
set knock.pitch=-5
inspect -o deeper
write -o deep.fx
FX
```

Listen to `deeper/mix.wav`. Verify that lowering the impact by five semitones left every pixel intact.

```sh
fx compare shot.fx deep.fx \
  --all-frames
```

For this edit, all 96 frames match (`"rgba_equal":true`) and the mix changes (`"audio_changed":true`).

### Review one pass at a time

The [example plan](examples/strike.plan) checks timing, adjusts the impact and delivers a movie plus sound layers. From the checkout root, use `fx run examples/strike.plan -o auto` for an unattended run. For a checkpoint after every pass, use manual mode.

```sh
fx run examples/strike.plan \
  -o gated --manual
fx status gated
```

Each pass returns a JSON line. Open `preview` and resolve `artifacts` relative to `dir`. Run each approval **only after reviewing that pass**.

1. `fx approve gated draft -s blade.width=.7` accepts the draft and widens the blade for the next pass.
2. `fx approve gated impact` accepts the new impact and starts delivery.
3. `fx approve gated deliver` accepts the final files and closes the job.

To pause a running job, call `fx stop gated` from another shell. After an interruption, `fx resume gated` keeps the saved inputs and edits, reuses valid render frames and can restart encoding. A pending review stays pending. See [pass controls and recovery](docs/passes.md).

## Presets

<a href="showcase/ink.mp4"><img src="showcase/ink.png" width="49%" alt="Ink curling around a vermilion sun"></a>
<a href="showcase/eclipse.mp4"><img src="showcase/eclipse.png" width="49%" alt="Eclipse bending a bright disk around a dark lens"></a>
<a href="showcase/ascension.mp4"><img src="showcase/ascension.png" width="49%" alt="Ascension lifting a faceted jade model in a gold ring"></a>
<a href="showcase/inferno.mp4"><img src="showcase/inferno.png" width="49%" alt="Inferno rising through sparks and dark smoke"></a>

Try `fx new ink -o ink.fx` or substitute another preset. Each name links to its editable scene.

| Preset | Preview |
| --- | --- |
| [strike](examples/strike.fx) | [Blade arc and layered impact](showcase/strike.mp4) |
| [ink](examples/ink.fx) | [Brushwork and a vermilion sun](showcase/ink.mp4) |
| [eclipse](examples/eclipse.fx) | [Matter orbiting a dark lens](showcase/eclipse.mp4) |
| [inferno](examples/inferno.fx) | [Fire, smoke and embers](showcase/inferno.mp4) |
| [frost](examples/frost.fx) | [A fan of ice crystals](showcase/frost.mp4) |
| [storm](examples/storm.fx) | [Forked lightning and a return strike](showcase/storm.mp4) |
| [rail](examples/rail.fx) | [A beam threading the target](showcase/rail.mp4) |
| [seal](examples/seal.fx) | [A brass flower unfolding](showcase/seal.mp4) |
| [airlock](examples/airlock.fx) | [A sliding door and two locks · WAV](showcase/airlock.wav) |

**3D example** · [Ascension](showcase/ascension.mp4) uses a local model. Keep [its scene](examples/mesh/ascension.fx) beside [jewel.glb](examples/mesh/jewel.glb). The [mesh guide](docs/meshes.md) covers static GLB and geometry-only OBJ imports, animated transforms and surface sparks.

## Kinds

Use `fx list` for the installed catalog and `fx spec` for scene syntax. Request individual controls with `fx spec slash.width,bolt.sweep`. For fire, `fx spec fire` describes the image and `fx spec sfx.fire` describes the sound.

| Layer | Kinds |
| --- | --- |
| Motion | slash, trail, beam, bolt, vortex, warp |
| Debris and flow | cracks, sparks, shards, dust, fire, smoke, ink |
| Light and shapes | light, flash, halo, rays, wave, ring, seal, orb, portal |
| Custom | field, sprite, mesh |
| Sound | whoosh, impact, crack, metal, debris, rumble, thunder, charge, zap, fire, wind, glass, sample |

## Export

```sh
fx render shot.fx -o cut.avi
fx audio shot.fx -o mix.wav \
  --stems layers
fx atlas shot.fx --wav -o game
```

- **Game** · Use `game/atlas.png` as a transparent flipbook. The UVs in `game/manifest.json` start at the top left. Play `game/mix.wav` from frame zero. The `hit` event lands on frame 30, sample 24,000. For separate RGBA frames use `fx sequence shot.fx --transparent -o frames`.
- **Sound** · The 48 kHz stereo mix is 24-bit PCM. Each active cue gets an aligned float WAV before limiting. See [sound layers, curves and WAV inputs](docs/sound.md).
- **Compositing** · The default stage shows scale, depth and light spill. Use `fx spec plate` to place an effect on a [still PNG or numbered PNG sequence](docs/plates.md). Add audio separately. Transparent output and atlases omit the stage, plate and plate placement.
- **Video** · AVI includes sound. GIF and APNG are silent. MP4, WebM and MOV require a compatible FFmpeg executable on `PATH` or specified by `FX_FFMPEG`.

Scenes run up to 60 seconds, with a maximum of 4,096 pixels per side and 9 megapixels per frame. See `fx spec scene` for limits. To measure local render times and JSON reply sizes after building, run [`python3 tools/benchmark.py --rounds 3`](tools/benchmark.py).

Strikeframe and its original examples are [MIT licensed](LICENSE).
