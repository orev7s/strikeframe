# Strikeframe

**Design game effects and their sound in one text file.** Move a hit by three frames and the blade, sparks and impact sound move together. Strikeframe’s `fx` CLI renders locally on the CPU, from a shell or a coding agent.

[![A red and gold blade trail strikes the gray target on Strikeframe’s reference stage](showcase/strike.png)](showcase/strike.mp4)

[Watch the cut with sound](showcase/strike.mp4) · [Read the scene](examples/strike.fx) · [Try a preset](#presets) · [Work with an agent](#agent-workflow)

## First shot

From the source checkout on Linux, use a current stable Rust toolchain with Cargo and a system linker. In a POSIX shell, build once and put this checkout’s binary first for the current shell.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
```

Already have the binary? Use `./fx` from its directory or `fx` if installed on your path. Run these three commands with fresh output names.

```sh
fx new strike -o shot.fx
fx frame shot.fx -a hit -o hit.png
fx inspect shot.fx --size 360x240 -o review
```

Open **`hit.png`** for the frame above. Check the windup and recovery in **`review/sheet.png`**, then listen to **`review/mix.wav`**. Inspection also returns paths to a reverse view, sound plot and JSON report. No GPU, server or external encoder is required.

## Change one thing

Try a wider blade. The comparison renders both versions at the same three instants. Only the last command writes a new scene.

```sh
fx check shot.fx --show blade
fx compare shot.fx -s blade.width=.7 -a hit-3f,hit,hit+3f -o wider
fx patch shot.fx blade.width=.7 -o wide.fx
```

Open `wider/compare.png`. The JSON result reports `"audio_changed":false`. To move the whole strike instead, edit `mark hit 500ms` in `shot.fx`. The layers use relative times, just like this complete miniature scene.

```text
scene "First cut" dur=1.5s fps=60
mark hit 500ms
slash blade at=hit-168ms dur=400ms color=#ff163c
flash spark at=hit
sfx knock impact at=hit gain_db=-5
```

## Agent workflow

Keep `fx session` open for quick trials. Send one command per line on stdin and read one JSON reply per line on stdout, including errors. Save before closing the pipe.

```sh
printf '%s\n' 'show blade' 'set blade.width=.7' \
  'frame -a hit -o wide.png' 'write -o take.fx' 'quit' | fx session shot.fx
```

For work that must survive a disconnect, the [example plan](examples/strike.plan) splits the shot into draft, impact and delivery. Choose automatic execution or stop after every pass for review.

```sh
fx run examples/strike.plan -o auto
fx run examples/strike.plan -o gated --manual
fx status gated
```

Open the returned `preview` before approving. Run `fx approve gated draft -s blade.width=.7` to accept the draft and apply the edit to the following pass. Review `impact` and `deliver` separately. After interruption, `fx resume gated` continues unfinished work and preserves pending approvals. See [pass controls and recovery](docs/passes.md).

## Presets

Run `fx list` for embedded presets and all visual and sound kinds. Try `fx spec` for the scene language, `fx spec slash.width` for a single parameter or `fx help frame` for command options.

| Scene | What to look for |
| --- | --- |
| [strike](examples/strike.fx) | Blade arc, contact flash and layered impact |
| [storm](examples/storm.fx) | Branching lightning and a second strike |
| [frost](examples/frost.fx) | A spreading ice front and shattering crystals |
| [rail](examples/rail.fx) | A beam threading the target |
| [inferno](examples/inferno.fx) | Fire, smoke and drifting sparks |
| [ink](examples/ink.fx) | A dark wash and vermilion spatter |
| [seal](examples/seal.fx) | A drawn seal and a brass flower |
| [eclipse](examples/eclipse.fx) | Orbiting matter and a dark lens |
| [airlock](examples/airlock.fx) | A mechanical sequence designed in sound |

## Export

```sh
fx render shot.fx --size 450x300 -o cut.avi
fx audio shot.fx -o mix.wav --stems layers
fx atlas shot.fx --wav -o game
```

AVI includes the stage and sound. The game export contains transparent tiles, UVs and events in `game/manifest.json`, plus `game/mix.wav`. For individual transparent frames use `fx sequence shot.fx --transparent -o frames`.

GIF and APNG are silent. MP4, WebM and MOV require a compatible FFmpeg executable on `PATH` or at `FX_FFMPEG`.

[Sound design and stems](docs/sound.md) · [Import GLB or OBJ](docs/meshes.md) · [MIT license](LICENSE)
