# Lantern comparison

Two agents made a two-second game effect independently. **Strikeframe** (fx, left) rendered the finished shot faster. **Blender** (right) reached submission sooner with fewer recorded text tokens. Both landed the hit on frame 16 and returned exactly to the plate.

[![Frame 16. Strikeframe on the left and Blender on the right. Both show a copper star over a rising teal seal.](results/comparison/pair-16.png)](../../showcase/duel.mp4)

[Play MP4](../../showcase/duel.mp4) · [APNG](results/comparison/motion.png) · [Verify](#verify-or-repeat) · [Fixed build](REPEAT.md)

| One shot | fx | Blender |
| --- | ---: | ---: |
| First proof (s) | 115.95 | 159.41 |
| Submitted (s) | 493.04 | 421.35 |
| Visible tokens | 26,787 | 15,125 |
| Median render (s) | 2.109 | 41.309 |

The [brief](brief.md), [poses](poses.png), [plate](plate.png), [jewel](jewel.glb) and [method](methods.md) were fixed before authoring. The agents chose their own lighting, sampling and motion between poses. Compare the editable [Strikeframe scene](fx/shot.fx) and [Blender script](blender/shot.py).

[Authoring](#authoring) · [Render cost](#render-cost) · [Image metrics](#image-metrics)

## Watch the light change

[Hit at 16/24 s](results/comparison/pair-16.png) · [Crown at 23/24 s](results/comparison/pair-23.png)

![At frame 23 both jewels block the far edge of the seal. Strikeframe retains a gold right facet and Blender has a cooler crown with finer spark tails.](results/comparison/pair-23.png)

Both versions have eight gaps, a thin inner ring, ten splinters and a rising, turning jewel. The flash hides most of the stone on contact. Watch the **right facet** as it emerges. By frame 23 teal catches the left side in both, but the right stays gold longer in Strikeframe. By 34 the ring is gone and the two shadows are easier to compare.

![Matching unscaled details of the light, shadow and fading flash on frames 19, 23 and 34.](results/detail.png)

These unscaled details start at (230, 122) and cover 260 × 256 pixels each. The [lossless APNG](results/comparison/motion.png) (6.91 MiB) pairs all 48 native 720 × 480 frames by index, with labels above. It rounds 24 fps frame boundaries to milliseconds. We encoded a silent 24 fps H.264 preview after timing with FFmpeg 9.0.2. Its 4:2:0 chroma may soften thin colored edges. We measured the original PNGs.

- **Strikeframe** starts with just three active pixels at frame 6. Some early arcs look stippled. At the crown, bloom softens the outer band, the grounding shadow looks compact and the warm key lingers into the requested cool phase. The sparks look more like straight blades.
- **Blender** adds a bright center through the gather. Its wider initial fan and curved tails read earlier, but some sparks cross the band. The star remains conspicuous at 19 despite the request for a near fade. Fine grain is visible on the floor and lower facets. The stone dims sooner in recovery.

## Authoring

Both fresh agents used gpt-6.3-astra, Ultra effort and the default tier. They shared the same preliminary stage orientation, brief, recorder and access rules. They worked concurrently on separate sets of four logical CPUs. Isolation relied on instructions on a shared host. Each rated their experience before seeing the other entry or replay. With one artist per engine, individual choices and tool effects are inseparable.

| Elapsed seconds | fx | Blender |
| --- | ---: | ---: |
| First proof | 115.952 | 159.407 |
| First review | 122.718 | 165.039 |
| Final review | 486.438 | 415.519 |
| Submitted | 493.041 | 421.353 |

Monotonic times run from the recorder’s `start`, before reading the brief. The first proof ends when a completed sheet returns with at least one pixel changed by 12 or more in any channel. Reviews mark acknowledgements. Submission includes reading, writing, waiting, rendering, revisions and ratings. It excludes setup and replay.

The first sheets covered **9 vs 4 frames** and the final ones **24 vs 17**, in fx then Blender order. The first visible proof measures when an effect appeared, regardless of how much of the brief was finished.

**What the pilots showed.** Strikeframe’s first sheet at 115.952 s showed the seal, flash and jewel. The artist added ten splinters at event 19 in the [fx ledger](results/fx/events.jsonl). The second sheet (event 20) showed them at **204.003 s**. Blender’s first sheet ([event 6](results/blender/events.jsonl)) already included them at **159.407 s**. This additional observation leaves the original first-proof measure unchanged.

### Visible text

| Recorder count | fx | Blender |
| --- | ---: | ---: |
| Calls | 41 | 21 |
| Native processes | 121 | 10 |
| Proofs | 8 | 5 |
| Errors | 1 | 1 |
| Input tokens | 8,028 | 7,971 |
| Reply tokens | 18,759 | 7,154 |
| **All visible tokens** | **26,787** | **15,125** |
| Through first proof | 11,476 | 8,890 |
| After first proof | 15,311 | 6,235 |
| Final source alone | 3,538 | 5,043 |

To check the breakdown, group each audit’s `calls` by `op` and sum input plus reply tokens.

| Recorder action | fx | Blender |
| --- | ---: | ---: |
| `start` | 1,435 | 1,436 |
| `run` | 5,433 | 3,880 |
| `read` | 4,171 | 0 |
| `put` + `edit` | 7,476 | 7,106 |
| `render` | 8,072 | 2,538 |
| `seen` + `finish` | 200 | 165 |

Input totals differed by just 57 tokens. Replies explain most of the gap. Strikeframe's two source reads returned 4,161 tokens. Its eight proof replies returned 7,817 tokens against Blender's 2,403 across five. [Focused queries](../../docs/discovery.md) and reading only the needed lines can keep replies small.

The recorder launched **109 frame commands plus 12 queries** for Strikeframe. Blender had **five multi-frame commands covering 55 frames plus five queries**. Those counts include repeated frames and reflect the recorder and each artist's selections. A complete replay uses one process per tool.

We used tiktoken 0.12.0 with `o200k_base` and `encode_ordinary` separately on each input and reply. Inputs contain shell-quoted arguments from the tool name onward, a newline and literal stdin. The recorder normalized local paths. No reply hit its 6,144-byte limit. The brief, lookups, edits, diagnostics, failures, proof logs and ratings all count.

The count excludes images, setup, dispatch, launcher prefixes, outside conversation, private reasoning, system and transport overhead. Source tokens overlap the history. These counts do not measure billing.

### The artists' own ratings

| Out of 10 | fx | Blender |
| --- | ---: | ---: |
| Discovery | 9 | 7 |
| Authoring | 8 | 8 |
| Iteration | 9 | 8 |
| Overall | 9 | 8 |

The **Strikeframe artist** found focused spec queries and shared curves useful. Validation rejected a point named `base` because it already existed. The artist aimed ten fields separately and spent several passes removing a hard edge between glow and shadow, eventually using over blending on the floor.

The **Blender artist** used introspection to find compositor sockets and facet normals. The first query failed on the obsolete `CompositorNodeMixRGB` type. The artist valued selective proofs and precise lighting, but needed extra setup for luminous edges and several sampling passes to reduce facet noise.

These are individual opinions. The [Strikeframe audit](results/fx/audit.json) and [Blender audit](results/blender/audit.json) include the reasons verbatim and per-call counts. Check the original [fx ledger](results/fx/events.jsonl) and [Blender ledger](results/blender/events.jsonl).

## Render cost

**Strikeframe** used one temporal sample at each numbered frame, procedural fields, the GLB mesh, six lights, seed 41 and bloom 0.27. **Blender** used Cycles CPU, adaptive sampling from 12 to 512 samples at threshold 0.020, seed 43, filter width 1.28, zero ordinary bounces and up to 20 transparent bounces. It built mesh ribbons, shaded the jewel with six suns and used a full-precision CPU compositor with Fog Glow and Standard view. No denoising or motion blur.

Temporal sampling and adaptive spatial sampling do different jobs. The timing comparison applies only to these two submitted scenes and settings. The test does not establish equal quality.

Wall times in seconds. The name beside each round gives the first process. Medians exclude warmup.

| Round · First | fx | Blender |
| --- | ---: | ---: |
| Warmup · fx | 2.371 | 40.098 |
| 1 · Blender | 2.109 | 40.251 |
| 2 · fx | 2.526 | 41.380 |
| 3 · Blender | 2.078 | 41.626 |
| 4 · fx | 2.110 | 41.238 |
| **Median** | **2.109** | **41.309** |

Dividing the unrounded Blender median by the Strikeframe median gives **19.58×** for these 48-frame exports. The measured ranges were 2.078–2.526 s and 40.251–41.626 s. Dividing each median by 48 gives 43.95 and 860.61 ms per frame, including a share of startup. These averages do not predict single-frame command latency.

| CPU seconds | fx | Blender |
| --- | ---: | ---: |
| Minimum | 4.635 | 145.307 |
| Median | 4.681 | 146.118 |
| Maximum | 4.781 | 146.647 |

[Observed peak resident memory](results/memory.csv) had medians of 18.6 and 364.8 MiB, with ranges of 18.2–18.9 and 362.8–366.3 MiB. A separate observer on CPU 7 sampled each direct child's Linux VmHWM about every 50 ms. Samples can miss a final increase and include shared pages. These supplemental observations are outside the replay driver.

All ten processes returned zero. All five sequences per tool had identical decoded RGB, including the warmup. The 24 and 17 frames in the artists' final proofs also matched their respective full exports. Strikeframe wrote opaque RGBA and Blender RGB, both 8-bit. Blender tagged sRGB and Strikeframe left the transfer untagged. We treated both as sRGB per the brief and preserved code values without a gamma adjustment.

### What the clock covers

One fresh native process at a time, from launch through exit, including scene setup, asset loading, rendering, compositing, PNG encoding and writes to new directories. The OS could cache files. There was no disk flush, cache reset or video encoding. CPU seconds sum child user and system time across threads. Four measured pairs followed one warmup pair. The first measured pair supplies every comparison image and metric.

We used a shared ARM64 Linux host with eight logical CPUs. Other project builds and renders stopped. The host was not reserved, so scheduling, cache state and load could vary. Both processes were pinned to CPUs 0–3, with four render workers, Rayon and OpenMP set to four and OpenBLAS to one.

- **Strikeframe 0.1.0** ran the frozen static aarch64 Linux musl release built with Rust 1.101.0 at `37ab3d9733e58a8a9914e3aaccf26dee61799bfe`. This primary series timed only that build. Its SHA-256 is `3d20185525fad7da0bb3297d1cb9b153abf4786d1c3553f474449f5d0c8337cd`. A separate issue in the allocation estimate for GLB batch jobs with a preceding check falls outside this test. The artists and observer used no batch jobs.
- **Blender 5.2.3 LTS** used the Debian ARM64 package `5.2.3+dfsg-1+b1`. Its local Python launcher selected isolated libraries and factory resources, then replaced itself with the native loader and Blender using the recorded startup flags. This startup cost is included. A mounted-filesystem listing warning appeared. No GPU, external renderer or shared scene cache was required.

[Environment and binary hashes](results/environment.json) · [Raw attempts](results/attempts.jsonl) · [Timing and decoded hashes](results/timing.json)

### Interrupted series

An earlier series began on 26 December 2026 at 22:09:15.412 UTC. Its [two warmups](results/interrupted/attempts.jsonl) finished in 2.251 and 40.187 seconds in the [same environment](results/interrupted/environment.json). The shell session exited with status 143 during round 1, Blender first. It had written 29 frames, 0–28. Frame 28's last file modification was at 22:10:26.971 UTC. The child’s exit code and elapsed time are unknown. We retained the partial record separately and restarted from round 0 at 22:10:46.255 UTC in a new directory with a persistent supervisor. Only the first complete series appears in the statistics.

## Image metrics

For each pixel we measured the largest absolute RGB channel change from the plate. A pixel counts as active at **12** code values and as bright detail at **48**. This also captures shadows. The union includes every pixel active in either render. Intersection over union (IoU) measures how much the masks overlap, from 0 to 1. Mean absolute error (MAE) averages absolute RGB differences on the 0–255 scale.

| Metric | ≥12 | ≥48 |
| --- | ---: | ---: |
| Union frames | 37 | 36 |
| Mask IoU | 0.496 | 0.544 |
| Union RGB MAE | 21.00 | 39.66 |
| Both active | 36 | 35 |
| Center (px) | 16.81 | 2.47 |
| Width Δ (px) | 14.72 | 13.80 |
| Height Δ (px) | 12.28 | 11.11 |

Whole-frame MAE was **1.175**. Shared dark pixels hide much of the difference. The means give each nonempty frame equal weight. When only one mask is active, IoU is zero. Geometry requires two active masks. We report the distance between unweighted centroids and absolute differences in bounding-box size. A single spark can set a bound. These measures describe differences, without grading the art.

At threshold 12, mask overlap falls from **0.720 at the hit** to **0.376 at the crown**. Frame 23 has 50,944 active pixels in Strikeframe and 23,680 in Blender. Over the same 54,216-pixel union, the mean signed RGB changes from the plate are (+24.96, +49.32, +40.24) vs (+17.68, +32.70, +26.99). The broader glow shifts the activity center even when the stones line up.

Both start on 6 and peak in summed activity on 16 at both thresholds. At 12, total active area peaks on 23 vs 16 and ends on 42 vs 41. At 48, area peaks on 16 in both and ends on 41 vs 40. Just five Strikeframe pixels still meet 12 at frame 42. On frames 0–5 and 43–47 every RGB value in both exactly matches the plate.

A supplemental check of the frame 23 spark spread found about **372 × 235 px** centered at (361, 235.5) vs **374 × 242 px** at (362, 244), against a target near 370 × 240 at (359, 245). The Strikeframe fan sits about 10 px high by this measure. This estimate uses the bounds of warm pixels with R ≥ 140 and R − G ≥ 35 outside the jewel rectangle [308, 408) × [148, 272). It depends on color and was added after the trial, outside the fixed metrics.

[All 48 rows](results/comparison/frames.csv) · [Summary and signed timing offsets](results/comparison/summary.json)

## Verify or repeat

From the repository root, follow the [Python setup](operator.md#prerequisites) first. Verifying the published evidence requires no renderer. It checks the lossless animation against native RGB hashes, the two stills, all 48 metric rows, input identities, run order and medians. The two audits reconstruct each edit history and recount the visible text. The analysis used Python 3.13.18, Pillow 12.1.1, NumPy 2.4.2 and tiktoken 0.12.0. The [checksums](SHA256SUMS) cover the frozen sources, scripts, evidence and preview. These unsigned records establish consistency. They cannot independently authenticate a clock, a rating or the artists' isolation.

```sh
d=benchmarks/duel
sha256sum -c "$d/SHA256SUMS"
python "$d/verify.py" "$d/results"
for t in fx blender
do
  a="$d/results/$t"
  e="$a/events.jsonl"
  python "$d/audit.py" "$e" |
    cmp - "$a/audit.json"
done
```

To measure your machine, put a release `fx` and Blender 5.2.3 on PATH and use a new output directory. Review the scripts first. Blender runs the supplied Python with your permissions. Expect different times and possibly different pixels on other builds or hardware.

```sh
d=benchmarks/duel
out=target/duel/repeat
python "$d/replay.py" "$out"
python "$d/verify.py" "$out"
```

See the [operator guide](operator.md) for a fresh author trial and the [fixed protocol](methods.md) for calculation details.
