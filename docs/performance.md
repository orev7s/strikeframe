# Measuring iteration speed

Use a warm session for repeated edits. The first frame loads the scene and prepares the stage. The next two commands change the blade and write a new PNG.

```sh
printf '%s\n' 'frame --size 384x256 -a hit -o g.png' \
  'set blade.width=.62' 'frame --size 384x256 -a hit -o i.png' \
  | fx session examples/strike.fx
```

## Reproduce

Run these commands from the source root with Python 3.9+ and Cargo. The benchmark uses the standard library, the release CLI, the supplied scenes and native encoders. No FFmpeg or display is needed. Use a new directory for each `--keep` run.

```sh
cargo build --locked --release --bin fx
python3 tools/benchmark.py --threads 4 --rounds 5 --size 384x256 --keep bench-small
python3 tools/benchmark.py --threads 4 --rounds 3 --size 900x600 --keep bench-large
```

Use `--fx PATH` to test a different executable. Add `--baseline PATH` to alternate two builds in opposite orders each round and check artifact hashes. A mismatch fails the run. Without `--keep`, temporary outputs are deleted. With it, each round retains inputs, images, WAVs, reports and AVI. The top-level `results.json` records host, worker count, version, binary and scene hashes, commands, timings, replies, byte counts and file hashes.

## Reference run

AArch64 Linux, eight logical CPUs, four Rayon workers, one CLI at a time. Rust 1.101.0, Cargo release profile, fx 0.1.0. Five paired rounds at 384×256. The baseline was the release build immediately before the stage, field, bloom and flow optimizations. All recorded media and report files matched byte for byte between builds.

Times are wall-clock milliseconds. The two middle columns show medians and the next column shows the observed range for the optimized build. Each command count represents one operation in the CLI or one input line in a session. Output includes the JSON newline. Files use short relative names in a clean directory.

| Operation | Before | After | Range | Commands | Stdout bytes | File bytes |
|---|---:|---:|---:|---:|---:|---:|
| Strike PNG, fresh process | 22.96 | 15.66 | 14.92–18.00 | 1 | 184 | 78,075 |
| Start session and get first PNG | 22.41 | 15.18 | 13.85–17.14 | 1 | 184 | 78,075 |
| Repeat the frame | 8.48 | 9.16 | 7.18–9.38 | 1 | 184 | 78,075 |
| Change width and render | 7.92 | 7.57 | 6.92–7.67 | 2 | 226 | 79,769 |
| Three nearby frames combined | 21.76 | 21.27 | 18.25–23.93 | 3 | 557 | 220,315 |
| Transparent PNG | 7.67 | 6.77 | 6.20–7.68 | 1 | 157 | 57,088 |
| Return to stage | 17.61 | 9.06 | 7.94–10.76 | 1 | 184 | 79,769 |
| Edited frame, 3 shutter samples | 15.76 | 15.13 | 14.23–17.55 | 1 | 185 | 79,285 |
| Inspect 5 times, including mix | 175.13 | 165.87 | 119.38–175.93 | 1 | 215 | 1,143,302 |
| Stereo 48 kHz 24-bit WAV | 13.37 | 13.21 | 12.49–16.09 | 1 | 147 | 460,844 |
| Full Strike AVI with sound | 467.12 | 365.94 | 316.66–402.09 | 1 | 110 | 1,777,920 |
| Frost first PNG | 25.42 | 18.40 | 16.75–18.54 | 1 | 185 | 78,109 |
| Frost repeat | 10.17 | 8.81 | 8.27–10.06 | 1 | 185 | 78,109 |
| Inferno first PNG, 3 samples | 530.35 | 196.94 | 186.90–214.38 | 1 | 187 | 78,999 |
| Inferno repeat, 3 samples | 119.27 | 74.31 | 70.16–78.49 | 1 | 187 | 78,999 |
| Corona first PNG, 12 fluid grids | 169.70 | 58.88 | 53.91–61.31 | 1 | 183 | 71,051 |
| Corona repeat | 8.92 | 7.35 | 6.22–8.96 | 1 | 183 | 71,051 |
| Corona nearby seek, per frame | 21.30 | 10.59 | 6.96–19.17 | 1 | 183–190 | 69,127–71,108 |

Strike uses `hit` at 500 ms. The three-frame sequence uses `hit-3f`, `hit+2f`, `hit+8f`. The review samples start, two frames before hit, hit, three frames later and end. The 1.6 s movie includes all 96 frames at 60 fps, MJPEG and stereo PCM. Review, audio and movie each start a fresh process with the original scene. The other scenes each start a separate session. Frost uses `hit`, Inferno uses `hit+26f`. Three samples use the default 0.55-frame shutter. All other frames use one sample.

[Corona](../tools/fixtures/corona.fx) runs twelve 64×64 seeded fire grids together with light, sparks and a ground ring. It starts at `hit+27f`, repeats that frame and seeks through offsets 28, 29, 28, 27, 29, 34, 35, 39, 40, 39, 38, 39. The last row pools these 60 seeks over five sessions. Each revisit must reproduce its previous PNG. A separate Linux run of the same sequence measured a median process high-water mark of 20,436 KiB across five sessions.

At **900×600**, three paired rounds gave these additional results.

| Operation | Before median, ms | After median, ms | After range, ms |
|---|---:|---:|---:|
| Strike fresh | 106.93 | 60.32 | 54.94–67.51 |
| Change width and render | 29.42 | 24.94 | 15.25–34.65 |
| Return to stage | 80.83 | 34.21 | 18.77–47.59 |
| Full Strike AVI with sound | 1,644.94 | 1,526.73 | 1,524.00–1,529.67 |
| Frost repeat | 45.93 | 34.52 | 33.48–35.69 |
| Inferno first PNG, 3 samples | 585.61 | 439.98 | 415.59–482.60 |
| Inferno repeat, 3 samples | 274.01 | 273.30 | 270.09–276.14 |

## What affects the numbers

- Fresh timings start before process creation and end after process exit. The first session timing starts before launch and ends on the first complete reply. Warm timings cover sending each line, flushing and reading its reply, including rendering and writing files. Hashing, scene copies and Python result processing are outside the timers. OS file caches remain enabled. Host load and CPU frequency vary.
- The largest gains here were in stage creation, returning from alpha output, and advancing multiple independent fluid grids. Small repeated PNGs were slightly slower in this run. The large three-sample Inferno repeat changed very little. Every shutter sample still rasterizes, and a backward seek may replay fluid steps from a checkpoint.
- Each stage cache retains at most two generated views with up to 32 MiB of pixel buffers each. Large views can still be reused while active. The cache limit excludes live engine buffers, meshes, masks, flow checkpoints and encoders. Independent engines can share generated stages with `StageCache`. Simultaneous first misses can briefly allocate the same view more than once.
- A separate release library test loaded 12 Strike width variants into 12 engines, rendering one 900×600 frame each on one four-worker pool. Over three runs, a shared cache reduced median first-pass time from 365 to 205 ms and median resident memory after the pass from 328 to 80 MiB. This test used in-memory RGBA and excludes CLI scheduling, PNG and disk I/O.
- Timings describe this machine and these shots. Stdout bytes describe the replies for these specific paths. They do not estimate model tokens or billing.
