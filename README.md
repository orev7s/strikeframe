# Strikeframe

**Design game effects and their sound in one text file.** Shift the hit by three frames and the blade, sparks and impact move together. Run `fx` locally from a shell or a coding agent.

[![A gold arc catches a spinning moon on the Strikeframe stage](showcase/reel.png)](showcase/reel.mp4)

[**Reel with sound · 11.2 s**](showcase/reel.mp4) · [Moonfall](showcase/README.md#change-the-parry) · [12 shots](#one-board-12-shots) · [Agents](#agent-workflow) · [Game kit](showcase/game-kit/README.md)

## First shot

**Linux binary** · In the unpacked folder, run `./fx help`, then `export PATH="$PWD:$PATH"` in your shell.

**[Build from source](docs/packaging.md)** · Use current stable Rust, Cargo and a system linker. Run these commands from the project root.

```sh
cargo build --release --locked
PATH="$PWD/target/release:$PATH"
```

Check that `fx help` says Strikeframe. Try the opening [blade strike](showcase/strike.mp4) in any writable directory. The presets run offline on the CPU. The commands assume a POSIX shell. Use fresh output names.

```sh
fx new strike -o shot.fx
fx frame shot.fx -a hit -o hit.png
fx inspect shot.fx -o review
```

Open [the contact frame](showcase/strike.png) or your own `hit.png`. Follow the windup and recovery in `review/sheet.png`, then play `review/mix.wav`. The flash and impact land at 500 ms, frame 30 at 60 fps.

## One board, 12 shots

The [built-in batch](examples/studio.batch) needs only `fx`. Each shot has its own clock, scene and sound.

```sh
fx batch example | fx batch run - \
  -o studio --jobs 12 --manual
```

[![Twelve previews from Strike and Frost to a violet portal and a tidal wave](showcase/batch.png)](showcase/batch.png)

**Pick two.** Manual mode exits after every pass. Open the reported `preview` before approving. Widen the blade and give only Strike and Frost a six-frame review, a stereo mix and a larger still. The other ten previews stay available.

```sh
fx batch approve studio proof \
  --only strike,frost \
  -s strike:blade.width=.62
fx batch audition studio -o listen
```

Check the new board and play `listen/audition.wav`. Find one editable scene and its outputs with `fx status studio/shots/strike`. To accept both, run `fx batch approve studio finish`.

**Combine the picks.** [Assemble](docs/assembly.md) the edited shots on one timeline, starting Frost at frame 36. The two hits stay editable as `cut_hit` and `ice_hit`.

```sh
fx assemble \
  cut=studio/shots/strike \
  ice@36f=studio/shots/frost -o pair
fx check pair/scene.fx --audio
fx inspect pair/scene.fx \
  -a cut_hit,ice_hit -o both
```

Check the combined timing in `both/sheet.png` and `both/mix.wav`. Keep the whole `pair` folder with its scene and any referenced assets. See [batch recipes](docs/batch.md) to use your own scenes.

**Sound alone.** [Listen to twelve original effects](showcase/foley.wav) in [board order](showcase/foley.png), from a glass switch to a power failure. [Audition and remix](docs/audition.md) just the sounds you pick.

With `--jobs 12`, the board took a median **333 ms** on a shared Linux host with eight logical ARM64 CPUs. The [benchmark](docs/batch-performance.md) measured four warm runs of 12 single-sample 384×256 stills. Memory can limit concurrency below the requested cap.

## Agent workflow

Point a coding agent at `fx help` or the [optional skill](skills/strikeframe/SKILL.md). Try **“Lower the impact by five semitones. Prove every frame stayed the same.”**

Use `fx check shot.fx --ids --audio` for names, marks and mix warnings. Read values and limits together with `fx check shot.fx --show blade.width,knock.gain_db`. For repeated edits, keep [one session](docs/session.md) open. Read one JSON reply per command, including errors.

```sh
fx session shot.fx <<'FX'
set knock.pitch=-5
audio -o deep.wav
write -o deep.fx
FX
fx compare shot.fx deep.fx \
  --all-frames
```

Compare `deep.wav` with `review/mix.wav`. All 96 frames match (`"rgba_equal":true`) and the sound changes (`"audio_changed":true`).

**Move the hit.** Preview with `-s`, save a copy with `patch`, then check for trimmed sound tails.

```sh
fx compare shot.fx -s hit.at=550ms \
  -a 30f,33f,36f -o delta
fx patch shot.fx hit.at=550ms \
  -o late.fx
fx check late.fx --audio
```

Open `delta/compare.png`. Contact moved from frame 30 to 33. The flash, sparks and impact share the `hit` mark in [the source](examples/strike.fx).

### Continue after a stop

- Closing a plain session drops unsaved edits. Start with `fx session shot.fx --journal take` to keep edits and undo history. Reopen with `fx session --resume take` and use `write -o` to save a copy.
- For a restartable render, run the [three-pass plan](examples/strike.plan) from the project root with `fx run examples/strike.plan -o cuts`. From another shell use `fx stop cuts`, then `fx status cuts`. Once paused, use `fx resume cuts`. [Passes](docs/passes.md) reuse verified export frames.
- For the board use `fx batch stop studio`, `fx batch status studio` and `fx batch resume studio`. A pending review always waits for explicit approval. Omit `--manual` for unattended work.

## Make a new effect

Start a 300 ms bolt 18 ms early. Its default sweep takes 6% of its duration, so it arrives with the flash and zap. The `~` eases the wave’s radius.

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

Try `fx help inspect` for review options, `fx spec` for scene syntax, `fx spec bolt.sweep,sfx.pitch` for specific controls and `fx project target actor` for stage coordinates in pixels. See [iteration measurements](docs/performance.md) for frame timings and reply sizes.

### Presets

Try `fx new ink -o ink.fx`. Use `fx list` for all presets, visual layers and sound sources.

| Scene | Play with sound |
| --- | --- |
| [strike](examples/strike.fx) | [Gold-edged blade](showcase/strike.mp4) |
| [ink](examples/ink.fx) | [Brushwork and a red sun](showcase/ink.mp4) |
| [eclipse](examples/eclipse.fx) | [Matter orbiting a dark lens](showcase/eclipse.mp4) |
| [inferno](examples/inferno.fx) | [Fire, smoke and embers](showcase/inferno.mp4) |
| [frost](examples/frost.fx) | [A fan of ice crystals](showcase/frost.mp4) |
| [storm](examples/storm.fx) | [Forked lightning](showcase/storm.mp4) |
| [rail](examples/rail.fx) | [A beam through the target](showcase/rail.mp4) |
| [seal](examples/seal.fx) | [A brass flower unfolding](showcase/seal.mp4) |
| [airlock](examples/airlock.fx) | [Two locks · WAV](showcase/airlock.wav) |

## Bring your own assets

<a href="showcase/sunwing.mp4"><img src="showcase/sunwing.png" width="49%" alt="Sunwing opens four painted wings"></a>
<a href="examples/mesh/tidefan.fx"><img src="showcase/tidefan.png" width="49%" alt="A red sun painted across the folds of a fan"></a>

- **3D** · [Sunwing](examples/mesh/sunwing.fx) plays a [rigid Blender clip](examples/mesh/sunwing.glb). [Tide Fan](examples/mesh/tidefan.fx) turns a [painted model](examples/mesh/tidefan.glb). Keep each model beside its scene. [Mesh support](docs/meshes.md) includes GLB and geometry-only OBJ. Skins and shape keys are unsupported.
- **Footage** · [Import a movie, PNG or WAV](docs/import.md) as an editable scene. Place effects over a [moving plate](docs/plates.md). Use [OpenEXR layers](docs/layers.md) for linear color and separate bloom. Only the [optional compositor helper](docs/blender.md) needs Blender.

To recreate the poster from the project root, render [Moonfall](examples/moonfall/moonfall.fx) with its [model](examples/moonfall/moon.glb) three frames after [contact](showcase/moonfall.mp4).

```sh
moon=examples/moonfall/moonfall.fx
fx frame "$moon" -a hit+3f \
  --size 1200x800 --samples 7 \
  --shutter .31 -o poster.png
```

## Export

```sh
fx render shot.fx -o cut.avi
fx audio shot.fx -o mix.wav \
  --stems layers
fx atlas shot.fx --wav -o game
```

- **Game** · Play `game/atlas.png` as a transparent flipbook using the top-left UVs and events in `game/manifest.json`. Start `game/mix.wav` at frame zero. Contact is at sample 24,000. See the [ready-to-use 96-frame kit](showcase/game-kit/README.md) or export separate PNGs with `fx sequence shot.fx --transparent -o frames`. Transparent exports omit the stage, plate and plate placement.
- **Sound** · The 48 kHz stereo master is 24-bit PCM. [Cue stems](docs/sound.md) are aligned float WAVs before limiting.
- **Video** · AVI includes sound. GIF and APNG are silent. Movie import and MP4, WebM or MOV export need a compatible FFmpeg on `PATH` or specified by `FX_FFMPEG`.

Scenes run up to 60 seconds at 1–240 fps, with at most 4,096 pixels per side and 9 megapixels per frame. See `fx spec scene` for limits.

Strikeframe and its original examples are [MIT licensed](LICENSE).
