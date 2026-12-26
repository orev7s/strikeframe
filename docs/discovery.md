# Find a control

Start with `fx spec groups` for a short index. Pick one prefix from a list such as `sparks|shards|dust`, then append a group name. Use spaces or commas to ask several questions in one call.

```sh
fx spec -k mesh.motion,sparks.motion,sfx.eq
fx spec light.spot,light.shadows sfx.space
fx spec light.cone,light.area.size,sfx.mid_hz
fx spec render.sampling,batch.run.jobs
```

- **Names.** `-k` or `--keys` returns a space-separated string per topic. Without topics it opens the index. For several whole kinds or commands, add the corresponding `common.visual`, `common.sfx` or `common.flags` names to each result. An empty string means that topic has no extra names. Focused groups such as `sfx.eq` always contain their own keys.
- **Details.** Use `fx spec mesh.motion` for a short explanation and `fx spec mesh.rate` for one setting. `mesh.motion.rate` also works. To see an example and the full list of settings, use `fx spec mesh`. Use `fx list` to find all available kinds.
- **Commands.** `fx spec commands` lists top-level commands. `fx spec batch` lists its subcommands. Try `fx spec -k batch.run`, then `fx spec batch.run.flags` for all its options or `fx spec batch.run.jobs` for one. Keep hyphens in names such as `run.delay-ms`. Use `fx help batch run` for syntax and examples.
- **Errors.** A failed group exits nonzero. Read the JSON on stderr. `partial` keeps the valid answers, `error` gives the first problem and `errors` lists multiple problems in request order. Duplicate topics are answered once. Retry just the missing topics.

## Work with a real shot

A plain `light` is a fading contact flash. Choose `type=spot` to shape a cone on surfaces. A sun takes `angle` instead of a local source radius. Compare valid controls with `fx spec -k light.spot,light.sun`. Use `light.aim` for independent target motion and `curves.light` for parameters that animate.

The following POSIX shell example works from a fresh directory. In a [session](session.md), drop the `fx` prefix. Read one JSON line from stdout per command, including failed queries.

```sh
cat > shot.fx <<'SHOT'
scene Cue
mark hit 250ms
light key type=spot at=hit
sfx pop crack at=hit
SHOT
fx session shot.fx <<'FX'
spec -k light.aim,sfx.dynamics
spec light.cone,mark.at,curves.light
set key.cone=~25,50 pop.ratio=2
show key.cone,pop.ratio
write -o take.fx
quit
FX
fx check take.fx --show key.cone,pop.ratio
```

Use a kind such as `light` for reference questions and the shot's ID such as `key` for edits. `show` returns the source value alongside its reference. A null value uses the default. Discovery does not render, mix, advance a pass or change undo history.

## Measure a narrower question

Which controls select and rotate a GLB clip, set spark direction and bounce, and adjust the equalizer? Both commands below give the names on the same release build.

| Request | Request bytes | Reply bytes | Request tokens | Reply tokens |
| --- | ---: | ---: | ---: | ---: |
| `fx spec mesh,sparks,sfx` | 24 | 2,383 | 8 | 680 |
| `fx spec -k mesh.motion,sparks.motion,sfx.eq` | 44 | 189 | 13 | 49 |

The focused request costs five extra tokens to type and saves 631 reply tokens. The combined visible text drops from 688 to 62 tokens. For a repeatable count, encode the literal command and captured stdout separately as UTF-8, including one final LF in each. These measurements use `tiktoken` 0.12.0 with `o200k_base` and `encode_ordinary`. They exclude tool wrappers and conversation history. Billing depends on the client and model.
