# From Blender to a game effect and back

Animate a rigid prop in Blender, time the effect and sound in Strikeframe, then adjust glow over footage in Blender. Start with [Sunwing](../examples/mesh/sunwing.fx) and its [animated GLB](../examples/mesh/sunwing.glb). Only the last step needs Blender.

To reuse Blender lamps, [export a light rig](blender-lights.md) as an editable `.fx` scene and combine it with a prop or effect.

![Folded and open wings at the same two instants in Blender, on the Strikeframe stage and back in Blender over blue.](../showcase/blender.png)

Left shows crops of the original unlit Cycles renders. Middle shows the game stage. Right shows the isolated EXRs after reducing bloom in the Blender compositor. At contact, **clip frame 24, scene frame 30 and compositor frame 31** all show the same pose.

## Render the shot

From the project root with `fx` on PATH, choose a fresh output folder.

```sh
shot="Sunwing take"
mkdir "$shot"
scene=examples/mesh/sunwing.fx
fx asset-info examples/mesh/sunwing.glb
fx check "$scene" --audio
fx frame "$scene" -a hit --samples 3 -o "$shot/stage.png"
fx sequence "$scene" --transparent --size 450x300 --samples 3 --wav -o "$shot/game"
fx layers "$scene" --frames 24..36 --transparent --samples 3 -o "$shot/layers"
```

The game folder contains 69 straight-alpha PNGs, a manifest and a 48 kHz stereo WAV. The 900×600 EXRs cover just the contact interval. Use `--all-frames` instead for the whole shot. `--transparent` removes stage occlusion and the light falling on the stage.

## Build an editable composite

Use trusted local files. The optional [helper](../tools/blender_composite.py) accepts **Blender 4.3.2 or 5.2.3 LTS**. It creates a new file with CPU compositing and no embedded scripts. Omit the last argument for a silent scene. For other versions, follow the [manual EXR setup](layers.md).

```sh
blender -b --factory-startup --disable-autoexec --python-exit-code 1 \
  -P tools/blender_composite.py -- "$shot/layers" "$shot/look.blend" "$shot/game/mix.wav"
blender -b --factory-startup --disable-autoexec "$shot/look.blend" -f 31
```

Check `preview/0031.png` beside the blend file. To render a second version with a tighter halo, change the **Bloom strength** factor in memory.

```sh
blender -b --factory-startup --disable-autoexec "$shot/look.blend" \
  --python-exit-code 1 --python-expr 'import bpy
scene = bpy.context.scene
tree = scene.compositing_node_group if bpy.app.version[0] == 5 else scene.node_tree
tree.nodes["Bloom strength"].inputs[0].default_value = 0.25' \
  -o "//quarter/####" -f 31
```

- The helper reads the [Image node](https://docs.blender.org/manual/en/latest/compositing/types/input/image.html) timing from `manifest.json`. Here it sets 30 fps, Frames 13, Start 25 and Offset 23. A full sequence uses Start 1 and Offset −1. Offset 0 there advances the hit and loses the last frame. Use a contiguous range or full sequence. Individual `-a` picks have different numbering.
- At factor 1, unclamped base plus bloom reconstructs beauty. Replace the first image input on **Over background** with your plate. Preserve premultiplied Linear Rec.709 and RGB at zero alpha, including pure light. The preview uses Standard. [Blender 5 moved the compositor into a node group](https://developer.blender.org/docs/release_notes/5.0/migration/compositor_migration/), so the edit above selects the tree by version.
- Move the blend file, EXRs and optional WAV together, preserving relative paths. For a [completed job](layers.md#resume-an-export), pass the directory containing its layers manifest. Save the blend file and previews in a sibling folder outside the job.

## Keep exact audio

Place the **full** WAV at frame 1, even for a range. The helper does this and rounds scene marks to the nearest timeline frame. Here the snap starts at sample 48,000. The master peaked at −2.30 dBFS, 83 samples later. To deliver only frames 24–36, take exactly 20,800 stereo sample frames from the native master.

```sh
fx import "$shot/game/mix.wav" --from 24f --dur 13f --fps 30 -o "$shot/selected"
```

Use `selected/audio.wav`. After moving and reopening this shot in Blender 4.3.2 and 5.2.3, both 24-bit PCM mixdowns matched every intended sample. Both appended 832 silent sample frames to the full shot and repeated the final 320 sample frames on the range. To trim a Blender mixdown with [fx import](import.md), omit `--from` and use `--dur 13f` for the range or `--dur 69f` for this full shot.

## Bring your own prop

Model, unwrap and bake in Blender. Put pivots at the hinges. [Export a single merged clip](meshes.md#time-a-blender-clip-to-an-impact) with sampled object and parent transforms, Y up, uncompressed GLB, opaque materials and an embedded sRGB base-color PNG on the first UV set. Other texture channels and material graphs stay in Blender.

Sunwing's `Unfurl` has seven channels over 1.6 seconds. The mesh starts at `hit-800ms`, so 24 frames into the clip at 30 fps, the wings open on the flash and snap at `hit`. Use `fx asset-info` to find the clip name and `clip=off` to inspect the rest pose.

Keep camera animation, deforming rigs, shape keys, 3D smoke or liquid caches, tracking, rotoscoping, general render passes and custom OCIO transforms in Blender. For these shots, use Strikeframe for separately timed effects and sound, then composite in Blender. Its EXR inputs here carry color and opacity only.
