# Composite HDR effects in Blender

Render the built-in strike once, then adjust the glow and exposure in the compositor. The Rust renderer writes scene-linear [OpenEXR](https://openexr.com/en/latest/TechnicalIntroduction.html) directly. You can run the export without Blender or FFmpeg.

```sh
fx new strike -o shot.fx
fx layers shot.fx -a hit --transparent --samples 3 -o contact
```

![Blender compositor comparison at the strike mark. Base, bloom, their sum, reduced bloom, a light background and a lower-exposure detail.](../showcase/layers.png)

The proof uses crops of that 900×600 render, composited in Blender 4.3.2. Red reached 12.69 at contact. With a standard sRGB display transform, 14,129 pixels had red above the display ceiling. Lowering the effect by four stops before compositing revealed 153 distinct displayed red levels among them.

## Wire the compositor

1. Load `contact/beauty/00000.exr` with an **Image** node. Check **Linear Rec.709** and **Premultiplied**. Match the scene resolution and use 100% scale. Use an **Exposure** node before the composite to recover hot detail.
2. Connect the footage to the first image input of [Alpha Over](https://docs.blender.org/manual/en/4.3/compositing/types/color/mix/alpha_over.html) and the effect to the second. Set Factor to 1, Convert Premultiplied off and Premultiplied to 0. Connect the result to Composite. Set the footage's own input color space appropriately.
3. To control glow independently, **replace** the beauty input with a **Mix** node set to **Add**. Feed `base/00000.exr` first and `bloom/00000.exr` second. Disable Clamp and Use Alpha. Factor 1 reconstructs beauty. Try 0.25 to retain the bright core with a tighter halo. All three images already include the same shutter sampling.

The files are lossless ZIP scanlines with four 32-bit float channels. Base contains the render before bloom, including direct light and emission. Bloom carries just the filtered light at the scene’s bloom setting and has zero alpha. Setting `-s scene.bloom=0` leaves base unchanged and makes bloom black.

**Alpha measures opacity.** Smoke and mesh edges can attenuate the background. Pure additive light can have positive RGB with zero alpha, even across an entire frame. Preserve it with `foreground.rgb + (1 − foreground.a) × background.rgb` in [linear light](https://docs.blender.org/manual/en/4.3/render/color_management.html). Multiplying by alpha again erases the light. A bright plate naturally makes additive effects less saturated.

## Select a shot or a sequence

```sh
fx layers shot.fx -a hit,31f..36f --reverse --size 450x300 -s blade.width=.55 -o picks
fx layers shot.fx --all-frames --transparent --samples 3 -o motion
fx layers shot.fx --frames 28..33 --transparent --samples 3 -o segment
fx audio shot.fx -o mix.wav
```

- With no time option, the default matches `fx frame`. Use `-a` for up to 64 samples in request order, numbered from `00000`. In `picks`, file zero is the hit and files 1–6 are scene frames 31–36. Read `frames[].time_s` in `manifest.json` for each instant.
- `--all-frames` and inclusive `--frames FIRST..LAST` preserve zero-based scene numbers. Each manifest includes fps, marks, view settings, relative paths and peak RGB. For image sequences, copy the `blender` timing values to each Image node. Set Blender’s fps to match. Place the WAV at scene frame 1.
- With the 60 fps strike, use **Frames 96, Start 1, Offset −1** for `motion`. The hit at 0.5 s is `00030.exr` on Blender frame 31. For `segment` use **Frames 6, Start 29, Offset 27**. These settings were checked in the Blender 4.3.2 compositor.

For **direct** `fx layers`, use a new or empty directory. Files appear as they finish, beauty last for each index. The manifest appears only on success. After interruption, keep complete triplets and render from the first missing beauty index with the same inputs and options, e.g. `fx layers shot.fx --frames 32.. --transparent --samples 3 -o remaining`. The second directory starts at `00032.exr`. Keep the sources unchanged when joining chunks.

## Resume an export

For a long render, put `layers` in a [run plan](passes.md). Start with a small rehearsal. Inspect the PNG and the six EXR triplets, then approve the full sequence. Run each approval separately.

```sh
fx run - -o takes --manual <<'PLAN'
input shot.fx
pass rehearsal
  frame -a hit --size 360x240
  layers --frames 28..33 --size 288x192 --transparent
pass delivery
  layers --all-frames --size 450x300 --samples 3 --transparent -o motion
PLAN
fx approve takes rehearsal
fx approve takes delivery
```

Use `fx stop takes` during rendering, then `fx status takes` and `fx resume takes` once paused. Progress counts complete triplets in request order. Resume checks the saved index, time, job identity and all three files. It rerenders incomplete or damaged triplets and keeps verified work on either side. Each command publishes its directory together. After publication, treat the files as read-only and restore any damage from backup.

Resolve `manifest` against `dir`. Here the first manifest is `takes/001-rehearsal/002-layers/layers/manifest.json`. The PNG `preview` is a display proof. An automatic sheet samples the scene and can include times outside the export. For a specific preview time include a `frame` command as above. If several commands write manifests, `manifest` points to the last one and `artifacts` lists each product directory.

In a [batch](batch.md), try `layers -a {at} --size 288x192` in the proof pass. Use `--only` on approval to render a longer range for selected shots. Use `fx batch stop`, `status` and `resume` with the batch directory. Each selected shot has its own `dir` and `manifest` in the batch report.

Budget **48 bytes per pixel per triplet** before ZIP compression, about 25.9 MB at 900×600. Allow for asset snapshots, temporary writes and previews. Jobs hard-link the verified EXRs into the output where possible. Allow room for a second copy on filesystems without hard links. Keep the job together on trusted local storage.

## Limits

`--transparent` removes the stage, its occlusion and its received light. Authored masks still apply. [PNG plates](plates.md) composite in display space, so plate scenes require `--transparent` and export the unplaced effect. Place it over the original footage in Blender. Warp, screen and multiply operate only on content already in the render. They cannot modify footage added later. The files contain color and opacity only. There is no depth estimate for particles or translucent volumes.

For quick display previews and straight-alpha PNGs, use `frame` and `sequence`.
