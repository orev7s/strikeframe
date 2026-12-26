---
name: strikeframe
description: Create, revise, review or bake synchronized game VFX and sound with the Strikeframe fx CLI and editable .fx scenes.
---

Confirm `fx help` says Strikeframe. If another `fx` is on PATH, use the explicit binary path. Start with the supplied shot or use `fx list` and `fx new strike -o shot.fx`. Keep the requested staging, style and seed across revisions.

- Read `fx check shot.fx --ids --audio` before guessing controls. Query only the relevant kind or key with `fx spec slash.width`. Tie cues to a mark. A slash arrives at `at + dur × sweep`, so a 400ms slash with the default sweep starts at `hit-168ms`.
- Try `fx compare shot.fx -s blade.width=.7 -a hit-3f,hit,hit+3f -o wider` on Strike. Choose times from the actual shot. Use `--all-frames` to verify unchanged pictures or sound across the export.
- For quick trials send one line at a time to `fx session shot.fx`. Read each JSON reply, including errors. Use `write -o take.fx` before EOF. For resumable work use `fx help run`. At a manual gate show the preview and wait for explicit approval. Resume preserves the gate.
- Run `fx inspect shot.fx -o review` on the chosen take. Open the sheet, check onset, contact, peak and recovery, and listen to the mix through its tail. Check transparent exports on a contrasting background. Report any review you could not perform. Return the editable shot, its assets and requested outputs.
