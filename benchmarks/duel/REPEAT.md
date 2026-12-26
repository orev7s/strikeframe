# Lantern replay

**Every frame matched its original render.** We timed both finished scenes again after Strikeframe corrected its memory estimate for batch jobs with GLB assets. This shot uses a single sequence command. The fix affects a different code path.

| Median (s) | fx | Blender |
| --- | ---: | ---: |
| [Original](README.md#render-cost) | 2.109 | 41.309 |
| **Release repeat** | **2.205** | **40.979** |

Dividing Blender’s unrounded median wall time by Strikeframe’s gives **18.59×** on the repeat and **19.58×** originally. The repeat ranges were 2.037–2.306 s for fx and 40.456–41.805 s for Blender. Scheduling and caches can vary on this shared host. This test cannot attribute the timing change to the fix.

## All ten exports

Each process wrote 48 frames at 720 × 480 and 24 fps. Wall times in seconds include startup, scene construction, rendering, compositing, PNG writes and exit. All ten succeeded. Round 0 was the warmup. Only rounds 1–4 count toward the medians and ranges.

| # | fx | Blender |
| --- | ---: | ---: |
| 0 | 2.187651092 | 40.828280714 |
| 1 | 2.305546874 | 40.456418838 |
| 2 | 2.182323176 | 41.261648109 |
| 3 | 2.226948072 | 41.804879047 |
| 4 | 2.037458020 | 40.696355193 |

The [same driver](replay.py) ran one process at a time on ARM64 Linux, with four workers on CPUs 0–3. Strikeframe went first in the warmup and rounds 2 and 4. Blender went first in rounds 1 and 3. We kept the [scenes and sampling settings](README.md#render-cost), Blender 5.2.3 LTS, its launcher, Cycles CPU and CPU compositor unchanged.

Strikeframe 0.1.0 used the Linux ARM64 musl release from commit `1bf1ac902c5a65f59749117097326f2fd07e825a`. Its executable SHA-256 is `58b21a3d96da28da1299b540469c2466992e75d5a0f6f9a3b3781feb7be03930`.

[Environment](repeat/environment.json) · [Attempts](repeat/attempts.jsonl) · [Timings](repeat/timing.json)

### Sampled memory

Each cell gives the observed peak resident memory (Linux VmHWM) in KiB and the sample count in parentheses. An observer on CPU 7 sampled each process about every 50 ms. This includes shared pages and can miss a final increase.

| # | fx | Blender |
| --- | ---: | ---: |
| 0 | 19,088 (42) | 388,900 (789) |
| 1 | 19,216 (44) | 387,756 (779) |
| 2 | 19,076 (42) | 388,264 (794) |
| 3 | 19,168 (43) | 385,368 (805) |
| 4 | 19,220 (38) | 372,560 (779) |

## Check the frames

[Hit at 16](repeat/comparison/pair-16.png) · [Crown at 23](repeat/comparison/pair-23.png) · [APNG](repeat/comparison/motion.png)

All 480 decoded frames matched the corresponding tool’s original round 1 in every channel. Strikeframe’s PNGs and manifests matched byte for byte. Blender’s PNGs differed only in date and timing metadata. The paired images, [frame table](repeat/comparison/frames.csv) and [summary](repeat/comparison/summary.json) matched byte for byte.

At a threshold of 12 RGB code values, both effects began on frame 6 and peaked in summed activity at 16. Activity ended on 42 for fx and 41 for Blender. Both matched the plate exactly on frames 0–5 and 43–47.

The [authoring times, visible tokens and ratings](README.md#authoring) still describe the original sessions. The [earlier interruption](README.md#interrupted-series) remains separate. These timings apply only to the two submitted scenes. The [image metrics](README.md#image-metrics) describe differences without grading quality.

After [Python setup](operator.md#prerequisites), verify both records from the repository root without rendering.

```sh
d=benchmarks/duel
python "$d/verify.py" "$d/results"
python "$d/verify.py" "$d/repeat"
```
