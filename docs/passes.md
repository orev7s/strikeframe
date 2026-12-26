# Durable passes

Use `fx run` to execute a plan locally. Each pass publishes its files and flushes one JSON line. Open `preview` to review the result. The [example plan](../examples/strike.plan) starts with a timeline, edits the impact, then delivers an AVI, the mix and separate sound layers.

## Choose how to continue

Run straight through, or leave time to look at each result.

```sh
fx run examples/strike.plan -o cuts
fx run examples/strike.plan -o timed --delay-ms 1500
```

For explicit approval, use a fresh directory and run each command separately. Stop at any checkpoint for as long as you need. The process exits after each pass, so the terminal can close.

```sh
fx run examples/strike.plan -o review --manual
fx status review
fx approve review draft -s blade.width=.52
fx approve review impact
fx approve review deliver
```

Use the exact pass name in `approve`. An approval accepts the evidence just shown. Optional repeated `-s` edits apply once, starting with the following pass. The scene compiler checks the edits and the planned changes before saving approval. Later `set` commands can change the same keys. A stale name, an invalid edit or edits on the final approval leave the gate closed. The final approval returns `done`.

To pause an active run, use Ctrl-C or request a stop from another terminal.

```sh
fx stop cuts
fx status cuts
fx resume cuts
```

A stop request takes effect between commands, during a delay, or between render or encode frames. Ctrl-C can interrupt immediately. After an interruption or a crash, `resume` retries unfinished work. If a gate is waiting, `resume` shows that same gate. Neither a disconnect nor a timeout grants approval.

## Write a plan

Use one UTF-8 line per command, up to 1 MiB per plan. The first command is `input FILE.fx`. Resolve the scene relative to the plan, or to the working directory when reading the plan from stdin. Resolve assets relative to the scene.

```sh
fx new strike -o shot.fx
fx run - -o takes --manual <<'PLAN'
input shot.fx
pass shape
  check
  frame -a hit -o "first contact.png"
  compare -s blade.width=.6 -a hit,hit+4f
pass motion
  set blade.width=.6
  sheet --size 360x240 -a 0,hit-4f,hit,hit+6f,end
pass delivery
  audio --stems layers
  render --size 450x300 -o cut.avi
PLAN
```

* Name each nonempty pass once. Use up to 64 ASCII letters, digits, underscores and hyphens. Start with a letter, digit or underscore.
* Use `check`, `frame`, `sheet`, `inspect`, `compare -s`, `audio`, `render`, `sequence` or `atlas` with their usual options. Omit the scene argument. Use `fx help COMMAND` for option details. Give each option and value as separate words. Quote spaces, use `//` for comments, and keep shell syntax outside the plan.
* `set ID.KEY=VALUE ...` changes the working scene for all later commands. A command's own `-s ID.KEY=VALUE` applies only to that command. For comparisons, `-s` supplies the second version.
* Outputs get their own numbered command directories. Omit `-o` for a default name or specify a plain filename or directory name. The same rule applies to `--stems`. No output paths, overwrites, shell commands or in-place edits.
* The last frame, sheet or review is the pass preview. When needed, a small automatic sheet shows the latest edit or delivery. An audio pass can show the sound chart. To control exactly what gets reviewed, end the pass with `frame`, `sheet` or `inspect`.

## Read results from an agent

Read stdout one JSON object per line. The absolute `preview` points to a PNG. Resolve each name in `artifacts` against the absolute pass `dir`. The `pass` field names the latest completed pass and `next` names the upcoming or active pass. A waiting result includes a POSIX-quoted `approve` command. Code can directly pass `["approve", job_directory, result.pass]` as arguments to `fx` after review. Treat repeated reports of the same pass as one result.

`fx status DIR` shows progress without starting a runner. During a render, `frames` counts saved PNGs, `total` gives the frame count and `spool` locates them. Encoding can still be running when the counts match. A paused or failed job includes a `resume` command. Execution errors go to stderr as JSON with a failing exit code.

For details, read each command's `result.json`. Paths there are relative to that command's directory. Its `scene.fx` is the exact working scene for that operation, including any temporary overrides, with paths to the job's copied assets. You can use that file as input to a new plan. For a different plan or a new asset, start a fresh job and keep the previous review intact.

## Recovery boundaries

* Keep the job on a local filesystem with locking and atomic rename. Start with a new directory. One process owns the write lock, which the OS releases on exit. A run is resumable once initialization publishes the job directory. If interrupted before then, run the original plan again.
* Initialization copies the plan, scene and referenced assets, including planned variants. Later changes to the originals have no effect. Approval edits can only refer to assets already in the snapshot. Resume and approval verify copied inputs and committed outputs. On damage, restore the named file from a backup or start a new job. Treat the job directory as private working data. Checksums detect accidental corruption.
* A command commits its whole directory at once. An interrupted command can restart. A completed directory whose cursor update was interrupted is verified and adopted. Sequences, atlases, audio, sheets and inspection bundles use this command boundary.
* `render` additionally saves checksummed PNGs under `frames-NNN`. Resume reuses valid frames, redraws incomplete or damaged ones and can restart encoding without redrawing the scene. Keep space for both PNGs and the movie. After completion the spool can be removed if the frames are no longer needed.
* Delays start after the result line flushes. Restarting during a delay honors the remaining wall-clock time. A crash at the output boundary can replay a result. Use the same build and platform for reproducible recovery. Optional external encoders may vary across runs.
