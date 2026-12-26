# Twelve-shot batch measurements

On this shared eight-CPU host, the default batch made the [example board](../showcase/batch.png) in **438 ms** and finished both passes in **2.05 s**. Raising the cap to 12 reduced those medians to **333 ms** and **1.81 s**. The full run also used more CPU time and memory. Start with the default if other work is running.

## Reproduce

Use a release build on Linux with Python 3.9 or newer. The benchmark needs only the standard library, a writable temporary directory and the executable.

```sh
python3 tools/benchmark_batch.py target/release/fx --rounds 4 --full > results.json
```

Omit `--full` to run just the first two workloads. The script creates the scenes and assets locally, rotates the four modes after a warmup per mode and workload, and uses fresh processes and output directories. It records command arguments, replies, individual measurements, the executable digest and board hashes. Product checks and file counts run outside the timer.

| Workload | Batch jobs or separate commands | Wall ms, median (range) | CPU s | Peak RSS MiB, median / max | Stdout bytes | Files MiB |
|---|---|---:|---:|---:|---:|---:|
| Proof | 1 | 1082 (1027–1252) | 0.87 | 34.4 / 34.4 | 586–587 | 1.69 |
| Proof | Default | 438 (403–505) | 0.90 | 40.8 / 47.6 | 586 | 1.69 |
| Proof | 12 | 333 (325–387) | 0.99 | 61.0 / 64.8 | 588 | 1.69 |
| Proof | 12 × `frame` | 503 (487–544) | 1.09 | 33.4 / 33.6 | 2421 | 0.96 |
| Mixed | 1 | 2402 (2361–2412) | 2.07 | 33.6 / 33.6 | 423 | 13.89 |
| Mixed | Default | 841 (805–1157) | 2.25 | 51.3 / 53.2 | 422 | 13.89 |
| Mixed | 12 | 648 (642–699) | 2.48 | 83.5 / 86.6 | 424 | 13.89 |
| Mixed | 12 × `inspect` | 2320 (2061–2466) | 2.85 | 30.5 / 30.8 | 3355 | 13.10 |
| Full | 1 | 6493 (6057–6638) | 5.86 | 96.5 / 96.7 | 852–853 | 25.15 |
| Full | Default | 2054 (1934–2469) | 5.92 | 192.2 / 210.4 | 852 | 25.15 |
| Full | 12 | 1811 (1455–1998) | 7.98 | 242.6 / 260.4 | 856 | 25.15 |
| Full | 12 × `run` | 6449 (6074–6770) | 12.11 | 80.3 / 80.7 | 14243 | 23.82 |

## What was timed

- **Proof** runs the first pass of `fx batch example` with `--manual`. Each shot has its own time and one 384×256 PNG at one sample. The separate baseline renders the same frames from independently prepared scenes.
- **Mixed** inspects three times (`hit-6f,hit,hit+12f`) at 288×192 and one sample. It keeps the first nine example shots and adds an audio-only airlock, a rotating OBJ with a sampled WAV in a nested directory, and two fire grids plus smoke. Each shot includes a stereo mix and timing report.
- **Full** runs both example passes automatically. After proof, it inspects six times from start through hit to end at 450×300 with two samples, then renders a 900×600 still with four samples. Each separate `fx run` uses a matching two-pass plan. All cases retain the default 0.55-frame shutter.

All 12 proof files, 81 mixed review files and 108 full-run files matched byte for byte across modes, including PNGs, WAVs and review JSON where applicable. The boards also matched across worker counts. Only batch writes the combined board and index. Both batch and `run` also save recovery data. The separate commands ran one at a time with their usual internal parallelism. On the small proof, twelve separate processes beat a single batch worker.

## Reading the numbers

Four warm-cache trials per cell used the same AArch64 Linux release build (`fdd4291dafa9`, SHA-256 prefix). Eight logical CPUs were available. One-minute system load averaged 18.25 at the start and 16.39 at the end. Other work shared the machine, so these ranges describe this run. Wall time covers launch through exit and stdout collection. Twelve separate `fx --version` invocations took 29.4 ms in total, with a median of 1.52 ms. No startup cost was subtracted.

CPU is median total child user plus system time. RSS uses Linux `wait4` high-water marks, taking the largest process in a sequential set. File sizes are medians of the sum of logical file lengths in MiB. Stdout includes newlines and paths as printed. The temporary working directory was 101 bytes long. Batch prints absolute paths and one line per pass. Separate `frame` and `inspect` print relative paths here. Moving the test changes reply sizes.

The pass reports showed peaks of 1, 4 and 12 jobs respectively. During warmups, sampling `/proc` every 2 ms observed up to 2, 5 and 13 process threads, and 9 in a separate command. A separate live check saw 12 active shots on seven successive status calls. Their recorded intervals overlapped for 286 ms. A 24-shot check using the same mixed scenes and seed variants admitted 10 concurrent reviews under the reported memory limit and 12 subsequent two-sample 480×320 stills. Treat `--jobs` as a cap.

## Atlas exports and recovery

The **older build `fdd4291dafa9`** admitted three simultaneous atlas exports and 12 transparent sequences with `--jobs 12` on the same 12 example scenes. All 1,698 atlas tiles matched the sequence frames pixel for pixel, with identical timestamps, events and mixes. The newer scheduler estimates atlas memory from tile dimensions, padding and frame count. Both builds below reached **12 active atlas exports** in live status and the pass report. The 1 GiB scheduling estimate can still reduce concurrency for larger jobs.

```sh
fx batch example | sed '/^pass proof/,$d' > cards.batch
printf 'pass deploy\n  atlas --size 144x96 --samples 2 --wav\n' >> cards.batch
fx batch run cards.batch --jobs 12 -o cards
```

| Release build (SHA-256 prefix) | Median wall s (range) | CPU s | Peak RSS MiB | Tiles/s |
|---|---:|---:|---:|---:|
| New scheduler, original checkpoints `9c9cfa3b659e` | 4.30 (4.02–5.28) | 8.12 | 149.2 | 395 |
| Same scheduler, buffered PNGs and frame markers for progress `e1e477581e7e` | 3.20 (3.11–3.32) | 7.50 | 149.3 | 530 |

Three measured runs per build alternated order after a warmup on the shared eight-CPU host with local F2FS storage. Each used a fresh directory. Rates divide 1,698 tiles by median wall time including WAVs, review sheets, the board and [recovery checkpoints](passes.md#storage-and-recovery-boundaries). All 49 product and review files and 3,408 spool files matched the older build byte for byte. Spools added 10.34 MiB in file lengths and occupied 20.90 MiB of disk blocks in both builds. Sync latency and machine load affect these times. Direct `fx atlas` avoids checkpoint and review costs for a single export.

## Textured meshes and studio lighting

A later release comparison (`133c3d42aced` → `bef8d6985902`) tested 12 poses and color temperatures of a six-light rig using [Sunwing](../examples/mesh/sunwing.glb). Each shot produced one 384×256 frame. The scheduler now reads bounded metadata from a single saved GLB, including instanced triangle counts and embedded PNG dimensions. It budgets for mesh coverage, material and edge samples, and shadow geometry. Large, uncertain, multi-asset or cached workloads retain conservative allowances. The 1 GiB estimate can reduce the requested concurrency and always admits at least one job.

The estimated cost fell from 122.1 to 75.4 MiB per shot. With `--jobs 12`, all three rigs went from **8 to 12 overlapping shots**. The default stayed at four. The table shows median process wall times in milliseconds and the largest process RSS at the 12-worker cap.

| Shadows | Default ms, before → after | 12 cap ms, before → after | Peak MiB, before → after |
|---|---:|---:|---:|
| Off | 398 → 381 | 342 → 292 | 49.1 → 66.1 |
| One hard key | 382 → 431 | 337 → 376 | 49.6 → 66.6 |
| One soft key | 460 → 437 | 453 → 368 | 49.9 → 66.0 |

Four paired runs alternated build order after warmup on the shared eight-CPU Linux host. Wall times varied widely. Checking 12 GLB shots added 3–6 ms of median CPU time. The ordinary example proof stayed at 12 workers and took 367 → 424 ms (465 → 462 ms at the default). All proof frames and boards matched byte for byte.

In three further pairs, twelve fire proofs (1,124 → 1,094 ms) and the small atlas exports above (4,391 → 3,819 ms) both retained 12 workers. Eight 1800×1200 two-sample strike frames stayed at four workers (1,181 → 1,361 ms). Four 1920×1080 GLB frames with four shadow casters went from three workers to two (1,724 → 1,807 ms), reducing peak RSS from 435 to 308 MiB. All outputs matched across builds.

## Finish two choices

Run each command separately and review each board before approval. The ink sun and its highlight start two frames later at 60 fps. The frost impact gains 4.5 dB before limiting.

```sh
fx batch example > twelve.batch
fx batch run twelve.batch --manual --jobs 12 -o picks
fx batch approve picks proof --only ink,frost \
  -s ink:sun.at=hit-9.666667ms -s ink:lacquer.at=hit-9.666667ms \
  -s frost:rupture.gain_db=-6
fx batch approve picks finish
```

In a separate four-trial check after warmup, the selection command took a median **931 ms** (867–1093 ms) and printed 500–501 bytes. Only two finish directories appeared. The twelve proof outputs retained their hashes and modification times. Each revised review and still matched a standalone render with the same edits. To revisit a held option later, use `fx status picks/shots/strike` and follow its approval command.
