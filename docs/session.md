# Editing sessions

Use `fx session FILE` for fast edits and previews in one process. The scene, undo history and renderer caches stay in memory. By default only an explicit `write` saves scene text. Closing stdin or typing `quit` drops unsaved edits.

## Keep edits through an interruption

Start with a fresh journal directory. These two invocations can run in separate terminals at different times.

```sh
fx new strike -o shot.fx
fx session shot.fx --journal take <<'FX'
checkpoint base
set hit.at=550ms blade.width=.52 knock.gain_db=-6
checkpoint wide
frame -a hit --size 450x300 -o contact.png
FX

fx session --resume take <<'FX'
status
show hit.at,blade.width
rollback base
undo
write -o wide.fx
quit
FX
```

The first session keeps the edited shot even at EOF. The second returns to the starting scene, undoes that rollback and saves the wide version. The input stays unchanged. From another working directory use the path to the journal, for example `fx session --resume "../shots/take"`. Outputs and a second scene supplied to `compare` resolve from the current working directory.

## Drive the pipe

Send one UTF-8 command per line. Wait for its JSON line on stdout before sending the next. There is no startup message or prompt. Blank lines and comments have no reply. Quote paths and checkpoint names containing spaces. A command error has an `error` field and leaves the pipe open. Startup failures, including a busy or damaged journal, go to stderr with a failing exit code.

| Command | Result |
| --- | --- |
| `status` | Source path, available `undo` and `redo` counts and checkpoint names. Journals add the journal path, current `revision`, `source_changed` and any `asset_error`. |
| `show` or `show hit.at,blade` | Complete current scene text in `source`, or the requested values and rows. |
| `set ID.KEY=VALUE ...` | Validate and apply all changes together. Use `~` to remove an explicit setting. |
| `checkpoint NAME`, `rollback NAME` | Remember a version or switch to it. Names are unique. Rollback is undoable. |
| `undo`, `redo` | Move one step. A new set or rollback clears redo. Keep up to 32 steps and 32 named checkpoints. |
| `check`, `frame`, `sheet`, `inspect`, `compare`, `audio`, `render`, `sequence`, `atlas` | Use the usual options without the input filename. Temporary `-s` edits leave history unchanged. |
| `write -o FILE.fx` | Save a copy. Use `--force` for an existing output. Only transient sessions allow `write --in-place`. They check for external changes before replacing the source. |
| `help`, `list`, `spec TOPIC`, `refresh`, `quit` | Discover commands and settings, clear renderer caches or close the pipe. |

## Recovery boundary

In a journal, a successful `set`, `checkpoint`, `rollback`, `undo` or `redo` reply includes a **revision**. It starts at zero before the first edit and increments once per committed command. The process saves the complete new state before replying. A rejected edit or failure to publish leaves the live edit and its history intact.

A process can die **after** committing and **before** the reply arrives. Reopen with `--resume`, then use `status` and `show` before retrying, especially for undo or redo. Do the same after a directory sync error. Resume restores the last complete commit. It never replays a write, export or preview, starts a pass or grants approval.

Direct outputs can need a fresh path or cleanup after interruption. Retry unfinished previews or exports from the recovered edit. For frame-by-frame recovery of movies, sequences and atlases, save a copy with `write -o` and use it as the input to [durable passes](passes.md) with `fx run`.

## Linked files and storage

- The journal keeps scene text and the original absolute source location. You can move or copy the **closed journal directory** as a unit. A changed, missing or unreadable input sets `source_changed`. The recovered text remains available. Save to a different path.
- Meshes, samples and plate frames stay **linked**. Keep them in place relative to the original scene, including any used by earlier edits. Journal creation and `set` record checksums of referenced files, including muted samples. The session verifies active links before checks, previews, exports and writes. Changed or missing files block these commands. Use `status` or `show` to inspect the edit, then restore the original bytes, undo, or use `set` to point to a new file. `refresh` does not accept replacements.
- `write -o` preserves the scene's paths. Write beside the original scene or copy the linked media into matching locations first. A different file at the same relative path is rejected. Use `fx run` for a job with copied inputs.
- Keep the journal private on a local filesystem with file locking and atomic rename. One writer holds the lock until exit. Leave its internal files alone. The process syncs files before publication and syncs directories on Unix. After interrupted initialization, resume if the journal appeared or repeat creation otherwise. Use the same build and platform. Checksums detect accidental damage. Restore a damaged journal from a backup.
- A `set` writes one scene and a small index. Other edits update the index. The journal reuses at most 66 scene slots of up to 1 MiB each, plus an index up to 8 MiB and one temporary file.
- A journal remembers up to 8,192 distinct linked paths across edits. Each linked file must be a regular file of at most 4 GiB. The usual scene and media limits still apply. Initial checks read linked files in full. Unix sessions reuse checksums while file identity, size and change time match. Keep media stable during commands.
