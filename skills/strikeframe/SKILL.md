---
name: strikeframe
description: Author, revise, compare and export synchronized game effects or standalone sound with the Strikeframe fx CLI, editable .fx scenes and multi-shot batches.
---

Confirm `fx help` says Strikeframe. Use the explicit binary path on a name collision. Keep the requested staging, timing and seed across revisions unless changing them is the task.

## Find the smallest useful edit

- Start with the supplied scene or `fx list` and `fx new strike -o shot.fx`. Get IDs, marks and mix warnings with `fx check shot.fx --ids --audio`. Read values and limits together with `fx check shot.fx --show blade.width,knock.gain_db`. A null value uses the default.
- Use `fx spec` for syntax and `fx spec groups` for the index. Request just names with `fx spec -k mesh.motion,sparks.motion,sfx.eq`, then details with `fx spec mesh.rate,sfx.mid_hz`. On failure, read `partial` on stderr and retry only missing topics.
- Match the view and size in `fx project target actor --size 900x600` for pixels before plate placement. Inspect models with `fx asset-info model.glb`. Use `fx spec field,math,mesh` for custom shapes.
- A plain `light` is a flash. Use `type=spot shadow=1` to light a surface and cast a shadow. Check `fx spec light.aim,light.shadows` for aiming and softness controls.
- Tie picture and sound to a mark. The blade arrives at start + duration × sweep. A 400 ms slash at the default .42 sweep starts at `hit-168ms`. After moving a mark, run `fx check shot.fx --audio` on the revision. Extend `scene.dur` for trimmed tails.

## Choose the workflow

- Group times in one `sheet`, `inspect` or `compare` call. Preview with `fx compare shot.fx -s blade.width=.7 -a hit-3f,hit,hit+3f -o wider`. Save with `fx patch shot.fx blade.width=.7 -o wide.fx`. For exact RGBA and PCM checks, use `fx compare shot.fx wide.fx --all-frames` with matching timing and delivery settings.
- For rapid trials, keep `fx session shot.fx` open. Send one command per line without the scene path. Read each JSON reply, including errors. Use `write -o take.fx` before EOF. Add `--journal edits` at startup to keep history, then reopen with `fx session --resume edits`.
- For restartable exports, see `fx help run`. For independent designs, start with `fx batch example` or `fx batch example --audio`. Use `fx help batch` to run one board and narrow with `--only`. At manual gates, show the preview and wait for approval. Resume with `fx resume DIR` or `fx batch resume DIR` as appropriate.
- Inspect one batch shot via `fx status studio/shots/strike`. Use `fx batch audition studio -o listen` only when every selected shot has a mix. Use `fx help assemble` to combine picks on one timeline or package a scene with its assets.

## Review the result

Inspect the chosen revision, e.g. `fx inspect wide.fx -o review`. Open the sheet and check approach, contact, peak and recovery. Check silhouettes in reverse and camera-facing fields in the intended view. Test alpha over pale and dark backgrounds. Feather visible field boundaries. Listen through the tail and check flags in the report. For sound alone, use the waveform, spectrum and WAV. Report any checks you could not perform. Return the requested outputs and keep relative assets with the editable scene.
