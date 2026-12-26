# Durable passes

Use `fx run` when you want to review a series of edits or recover work after an interruption. The [example plan](../examples/strike.plan) checks a timeline, changes the impact, then publishes an AVI, a master WAV and separate sound layers. A [session journal](session.md) keeps interactive edits and undo history. If a direct or session export is interrupted, rerun that export from the beginning.

## Choose how to continue

Run all passes automatically, or add time to inspect each result before the next pass starts. Each run needs a fresh output directory.

```sh
fx run examples/strike.plan -o cuts
fx run examples/strike.plan -o timed --delay-ms 1500
```

For explicit approval, run these commands one at a time. Open the reported `preview` before each approval. The process exits at each gate, including the final one. You can close the terminal and come back later.

```sh
fx run examples/strike.plan -o review --manual
fx status review
fx approve review draft -s blade.width=.52
fx approve review impact
fx approve review deliver
```

Use the exact name of the waiting pass. Repeated `-s ID.KEY=VALUE` edits take effect together starting with the **next** pass. Later `set` commands can change the same keys. The runner checks the edits, future settings, review times and export constraints before saving consent. A stale name, invalid edit or edit on the final approval leaves the gate closed. After a successful approval, retry interrupted work with `resume`. The last approval returns `done`.

## Pause and recover

Use Ctrl-C for immediate interruption or request a pause from another terminal.

```sh
fx stop cuts
fx status cuts
fx resume cuts
```

A `stopping` reply acknowledges a request. Wait for `paused` before resuming. The runner checks for stops between commands, during a delay, between export frames and while assembling frames into the output. A long mix, file write or encoder finalization can take time. A pass that finishes first may reach `waiting` or `done`. A stop on an idle job just reports its state.

After a crash, run `fx status DIR` and `fx resume DIR` from any directory using the job path. The OS releases the writer lock when a process exits. Resume ignores stale stop requests and verifies the snapshot and committed work. At a gate it displays the same result. A timeout, broken pipe, disconnect or resume never grants approval.

## Write a plan

A UTF-8 plan has one command per line. The first command is `input FILE.fx`. Resolve the scene relative to the plan, or to the working directory for stdin. Resolve assets relative to the scene. Each text file has a 1 MiB limit.

```sh
fx new strike -o shot.fx
fx run - -o takes --manual <<'PLAN'
input shot.fx
pass shape
  check --ids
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

Name each nonempty pass once. Use up to 64 ASCII letters, digits, underscores and hyphens. Start with a letter, digit or underscore. Separate options and values with spaces. Quote names containing spaces. Use `//` for comments. Plans never invoke a shell.

| Plan command | Options and defaults |
| --- | --- |
| `set` | One or more `ID.KEY=VALUE` edits persist in the job. Use `~` as the value to remove an explicit setting. |
| `check` | `--ids`, `--audio`. The summary is in `result.json`. |
| `frame` | One `-a TIME`, default output `frame.png`. |
| `sheet`, `inspect`, `compare -s` | Up to 64 times with `-a`, including ranges like `28f..32f`. Default outputs are `sheet.png`, `review` and `delta`. Comparison edits affect version B. |
| `audio` | Master `mix.wav` and optional `--stems DIR`. |
| `render` | Default `movie.avi`. Use `--silent` to omit sound. See `fx help render` for formats and optional encoders. |
| `sequence`, `atlas` | Default directories `frames` and `atlas`. Both include a manifest and accept `--wav`. Atlas uses transparent tiles, defaults to 192×128, accepts `--columns` and `--padding`, and fits within 8192×8192. |
| [`layers`](layers.md#resume-an-export) | Recoverable EXR triplets and a manifest in `layers`. Default time matches `frame`. Choose `-a TIMES`, `--frames FIRST..LAST` or `--all-frames`. Use `--transparent` for plate scenes. |

Omit the scene argument. Each command except `set` accepts temporary `-s` edits. Visual commands accept `--size`, `--reverse`, `--transparent`, `--samples` and `--shutter`. See `fx help COMMAND` for units. Use direct commands or a session for `check --show` and `compare --all-frames`.

Each command gets a numbered directory. Use `-o NAME` for a different product name. Supply a plain file or directory name, including for stems. Output paths, overwrites and in-place edits are excluded.

## Read results from an agent

Automatic runs flush one JSON line per completed pass. `--delay-ms` starts after the line is flushed, and a restart honors the remaining wall-clock delay. Choose either a delay or `--manual`. A pause can add a status line. A crash at the output boundary can replay a result. Identify a pass by job and pass name.

* `pass` is the latest completed pass. Its files remain visible during later work. `next` names the upcoming or active pass. `command`, `line` and `completed_steps` locate work within it.
* `preview` is an absolute PNG path. The last frame, sheet, inspection or comparison after the last persistent edit wins. Without one, the runner adds a small sheet or audio review. A delivery after an explicit review keeps that review visible.
* `scene` is the absolute path to the working scene at that checkpoint, excluding temporary overrides. Reuse it for another plan. For an exact one-off variant open the command's `scene.fx`. Its `result.json` uses paths relative to the command directory.
* Resolve `artifacts` and optional `review`, `mix` and `manifest` against the absolute pass `dir`. Check `flags`, `peak_db`, `limited_frames` and `truncated` when present. A fresh `fx status DIR` after completion returns the same final index.
* At `waiting`, pass the arguments `["approve", job_directory, result.pass]` to `fx` after review. The `approve` string is POSIX-quoted. A `paused` or `failed` result includes a `resume` command. Execution errors go to stderr as JSON with a failing exit code.

## Storage and recovery boundaries

Keep each job on a local filesystem with file locks and atomic rename. A run becomes resumable when initialization publishes the job directory. If interrupted earlier, repeat the original run. One writer can run per job. Independent jobs use independent locks.

Initialization copies the plan, scene and referenced assets, including files needed by planned edits. Plate snapshots are limited to 4,096 PNGs and 4 GiB across edits. Original files may then move or change. Approvals can only use assets and plate frames already copied. Keep the job private and restore damaged inputs or committed products from backup. Checksums detect accidental damage. Use a fresh job to change the plan or introduce assets.

Each command publishes its entire directory at once. If the process dies before recording completion, resume verifies and adopts the published result. An unfinished check, edit, frame, sheet, inspection, comparison or audio command can restart as a unit.

**Movies, sequences and atlases also recover individual frames.** Each frame has a lossless PNG and a checksum marker. The writer syncs the PNG before renaming it, syncs the marker before publishing it and, on Unix, syncs the spool directory before starting the next frame. An interruption between the PNG and marker can require rendering that frame again.

`status` reports `frames`, `total` and the absolute `spool` path under `frames-NNN`. It reads recent markers between full job state saves, which occur at the first frame, every 16 frames, at the last frame and on a clean pause. The count can trail a just-saved frame. Resume checks **every** PNG and marker regardless of the count, reuses intact frames, repairs missing or damaged ones and can restart assembly even when the counts match. A missing progress directory or mismatched job identity stops recovery. See `reused_frames` and `repaired_frames` in the command's final `result.json`.

Budget for copied assets, the lossless PNGs, final products and temporary writes. Sequences use hard links to identical spool files when possible and copy otherwise. Treat both as read-only. Once the job is done, unneeded spool directories can be removed while retaining the published files. Use the same build and platform for reproducible recovery. External encoders may vary between runs.
