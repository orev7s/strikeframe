# Review many effects together

Give each design its own name, scene and sound. Render one small proof per shot, open a single PNG to compare them, then spend the full render budget on the ones you choose. The [twelve-shot example](../examples/studio.batch) is built into `fx` and needs no other files.

## Try the example

Run each line separately in a fresh directory. Open the reported `preview` before each approval.

```sh
fx batch example | fx batch run - -o studio --jobs 12 --manual
fx batch status studio
fx status studio/shots/ink
fx batch approve studio proof --only frost,ink -s frost:ice.value=#40a0fe -s ink:hit.at=1040ms
fx batch approve studio finish
```

The first line renders twelve 384×256 frames. Only frost and ink continue to the six-time inspection, stereo WAV and 900×600 four-sample frame. Both edits apply together. The other ten shots keep their original proofs. Use `fx status studio/shots/NAME` for one shot's editable scene, review and artifacts.

For an unattended run, omit `--manual`. Add an optional pause after each intermediate result. The process flushes one JSON line per pass and starts the delay after the flush.

```sh
fx batch example > shots.batch
fx batch check shots.batch
fx batch run shots.batch -o automatic --delay-ms 1000
```

## Write your own manifest

A single line can be a complete batch. Multiple shots may share a source. A manifest with no passes gets one pass named `proof`, with a small frame at each shot's own time or a waveform, spectrum and mix for sound-only scenes.

```sh
fx new strike -o "my cut.fx"
fx batch run - -o palette <<'BATCH'
shot original "my cut.fx"
shot sky "my cut.fx" red.value=#20b4ff blade.width=.63 at=hit+1f
shot low @airlock motor.pitch=-6
shot high @airlock motor.pitch=9
BATCH
```

Use `@NAME` for a built-in source from `fx list`, a quoted path for a file, or `shot NAME` followed by ordinary scene text. After the last shot, write [native passes](passes.md) once for everyone. Each command runs inside its own numbered directory. Use plain output names and omit the input argument.

```sh
fx batch run - -o game --manual <<'BATCH'
shot spark at=hit+2f
  scene "Brass sparks" dur=900ms fps=30
  mark hit 250ms
  flash contact at=hit color=#ff8628
  sparks scatter at=hit dur=475ms color=#ffbd58 count=48
  sfx click crack at=hit dur=185ms gain_db=-7
shot frost @frost
shot disk @eclipse at=crest
pass proof
  frame -a {at} --size 384x256
pass deliver
  frame -a {at} --size 450x300
  sequence --transparent --size 192x128 --samples 2 --wav
BATCH
fx batch approve game proof --only spark -s spark:scatter.count=70
fx batch approve game deliver
```

* `{at}` expands to the shot's `at=` time, otherwise `hit`, the first visible layer's peak or zero. Named marks follow timing edits. Literal numbers are seconds. Try `hit+7f` or `hit-30ms`.
* Put initial `ID.KEY=VALUE` edits after the preset or file. Keep vectors and curves together, such as `knock.gain_db=-6,-10`. Use `set` in a pass for persistent shared changes and `-s` on a command for a temporary variant.
* Use 1–64 shots and up to 128 passes. Shot names use up to 64 ASCII letters, digits, underscores and hyphens. Avoid a leading hyphen, case-only duplicates and reserved device names. Use exact names for selections and approvals.
* Files and inline assets resolve relative to the manifest, or the current directory for stdin. A referenced scene's assets resolve from that scene's folder. Use UTF-8, up to 1 MiB per manifest, scene or expanded plan. Quote spaces and use `//` comments.
* `fx batch check FILE` uses temporary snapshots to check sources, edits, asset paths and commands, then removes them. Allow temporary disk space for copied assets. It skips rendering, audio decoding and encoder startup. Use `fx check FILE.fx --audio` for a full sound check.

## Approve, narrow or branch

Manual mode exits at every gate, including the last one. Use the current `pass` from `fx batch status DIR`. Repeat `-s NAME:ID.KEY=VALUE` to change several settings. All selected scenes and edits are checked before any child advances. The final approval has no following pass to edit.

`--only NAME,NAME` narrows this and all later approvals, retaining manifest order. Omit it to keep all currently selected shots. An omitted shot stays at its own review gate. To take a different branch later, use its reported `scene` as the input of another batch. For example, after the first walkthrough the original fire proof can start a new job.

```sh
fx status studio/shots/fire
printf '%s\n' 'shot fire studio/shots/fire/001-proof/001-frame/scene.fx at=hit+26f heat.value=1.12' | fx batch run - -o hotter
```

Keep active shots under batch control. Advancing one with a separate `fx approve` can invalidate the group decision. Use `fx status` freely.

## Read results from an agent

Stdout contains absolute `preview` and `report` paths. Open the PNG for a comparison in manifest order. Inspections use the sampled peak when available, and the sound chart for audio-only scenes. `shots` counts the original set. `selected`, `completed` and `failed` describe the current selection. The board and report remain available while later work is running.

The JSON report holds ordered `shots` and the saved `decisions`. Each row includes `name`, `state` and `job`. Completed shots include the exact board image source in `tile` and the normal proof in `preview`. Resolve the paths in two steps.

1. Resolve the report's `preview` and each row's `job`, `dir`, `scene`, `preview`, `tile` and optional `spool` from the **folder containing the report**.
2. Resolve `artifacts`, `mix`, `review` and `manifest` from **that row's resolved dir**. These follow ordinary `fx status` conventions.

For example, after the first walkthrough the frost row has `dir` equal to `shots/frost/002-finish` and `mix` equal to `001-inspect/review/mix.wav`. The WAV is at `studio/shots/frost/002-finish/001-inspect/review/mix.wav`. The scene can go straight back to the CLI.

```sh
fx check studio/shots/frost/002-finish/002-frame/scene.fx --ids
```

Move a whole idle batch together. A new `fx batch status DIR` resolves the summary from the new location. The report's relative paths and original imagery remain valid.

## Stop, recover and repair

```sh
fx batch stop automatic
fx batch status automatic
fx batch resume automatic --jobs 2
```

A stop requests a pause, including queued shots. In-flight work stops between commands or export frames. Wait for `paused` before resuming. A pass can finish first. An idle stop only reports status. After Ctrl-C, a killed process, a failed command or a closed pipe, resume the batch from any directory using its path. A waiting manual review still needs explicit approval. The chosen names and exact edits are saved before workers advance. A restart follows that decision once, verifies committed work and reuses finished export frames. A disconnect at the output boundary can replay a pass notification.

If one shot fails, successful siblings keep their products. Read the failed row's `error`, correct the cause, then use `fx batch resume DIR`. For example, free disk space, restore an unchanged asset from backup or move an unrelated file out of a blocked destination. The batch verifies completed siblings without rerendering them. A bad source or plan detected during initialization leaves no published batch. Fix it and repeat the run. To change a published plan or introduce new assets, start a fresh batch from the relevant saved scenes.

## Limits and cost

One local process shares a bounded Rayon pool between shots and the renderer. The default is up to four workers, limited by available parallelism. `--jobs 1` through `--jobs 32` set a cap. An override on `resume` or `approve` applies to that invocation. `jobs` reports the pass cap and `peak` the maximum number of simultaneous shot operations, including job verification and I/O. `elapsed_ms` covers the pass and board work. Per-shot `start_us` and `elapsed_us` are relative to that pass attempt.

The scheduler estimates working memory from dimensions, masks, fluids, media and command type. It admits fewer simultaneous shots when their estimated total exceeds 1 GiB, with a minimum of one. This estimate is a scheduling aid. Large assets, codecs, staging buffers and a single very large shot can use more memory. Resolution, samples and sound settings are preserved. Generated stages share a small cache. Each shot keeps an independent scene, assets, render state and checkpoints.

Use a trusted local filesystem with file locking and atomic renames. Budget for copied assets per shot, frame spools and outputs. Keep committed files intact. A batch becomes resumable when the initialized directory is published. See [durable passes](passes.md) for individual job recovery and storage limits.
