# Bring a Blender light rig into Strikeframe

Run the [optional exporter](../tools/blender_lights.py) inside **Blender 4.3.2 or 5.2.3 LTS**. Use trusted local files and a new `.fx` path on a filesystem with hard links. Only Blender reads the blend file. The output is an ordinary scene with one editable `light` row per lamp, ready to render on another machine with just `fx`.

```sh
blender -b --factory-startup --disable-autoexec studio.blend \
  --python-exit-code 1 -P tools/blender_lights.py -- rig.fx --gain .5 --shadow .6
fx check rig.fx --ids
fx frame rig.fx -a 0f -o stage.png
```

By default Blender's current pose holds for one second. Add `--frames 7..37` to bake **31 frames**. Blender 7, 22 and 37 then land on native 0f, 15f and 30f. The helper samples evaluated world transforms, parents, constraints and numeric light settings once per frame. Native tracks interpolate linearly and hold the last sample for its full interval. Subframes can differ from Blender. Use an integer 1–240 fps, 1–128 inclusive frames and a duration of 10 ms to 60 s.

## Try a sweep on an unlit prop

From the project root with `fx` on PATH, choose a fresh folder. This moves Blender's factory point lamp in memory at 30 fps. Both [assembly](assembly.md) inputs use that clock. The jewel has `power=0` so the moving lamp supplies its illumination.

```sh
mkdir relight
blender -b --factory-startup --disable-autoexec --python-exit-code 1 \
  --python-expr 'import bpy
bpy.context.scene.render.fps = 30
lamp = bpy.data.objects["Light"]
lamp.data.color = (1, .52, .19)
lamp.data.shadow_soft_size = .35
for frame, pos, energy in [(7, (-3, -1, 2), 0), (22, (-1.4, -2.3, 4.2), 220), (37, (2, -1, 2), 0)]:
    lamp.location = pos
    lamp.keyframe_insert("location", frame=frame)
    lamp.data.energy = energy
    lamp.data.keyframe_insert("energy", frame=frame)' \
  -P tools/blender_lights.py -- relight/sweep.fx --frames 7..37 --range 5 --shadow .7
cp examples/mesh/jewel.glb relight/
printf '%s\n' 'scene Gem fps=30 dur=31f' \
  'mesh gem path=jewel.glb pos=0,3,-.45 radius=1.58 angle=-48 pitch=-14 roll=5 power=0 dur=30f fade_in=6f fade_out=6f' \
  > relight/gem.fx
fx assemble prop=relight/gem.fx rig=relight/sweep.fx -o relight/lit
fx frame relight/lit/scene.fx -a 15f -o relight/peak.png
fx sheet relight/lit/scene.fx -a 0f,9f,15f,21f,30f --size 360x240 -o relight/timing.png
```

The JSON line lists IDs in object-name order. Names become lowercase ASCII with an `l_` prefix, underscores and numeric collision suffixes. Here the lamp is `l_light` and becomes `rig_l_light` after assembly. Try `-s rig_l_light.color=#63ceff` on a fresh frame. Use `fx spec light.spot` for a focused example.

## Fit the rig

* **Space.** Subtract `--origin X Y Z` in Blender world coordinates, multiply by `--scale` (default 1), then map `(X,Y,Z)` to `(X,Z,-Y)`. The default origin is zero, at stage floor center. One raw Blender unit becomes one stage unit regardless of unit display settings. A capsule is two units high. [Mesh fitting](meshes.md#fit-and-motion) recenters and rescales a GLB separately. Match its rest center, position and scale when placing the rig. Bake any extra mesh rotation into the rig in Blender.
* **Aim and size.** Local −Z becomes the direction from `pos` to `to`, one stage unit apart. A sun uses only this direction and its angular diameter. Point and spot use the lamp radius. A disk uses half its diameter including world scale. Local sizes and custom cutoff distances follow `--scale`. Otherwise `--range` sets reach in stage units, default 8. Spot size gives the full cone in degrees and Blend gives approximate edge feather.
* **Area shapes.** Use a circular disk with 180° spread. Opt into `--equal-area` to turn a square, rectangle, ellipse or stretched disk into a disk of radius √(area/π). The JSON reports the approximation. This preserves area and facing but loses aspect, roll and directional highlight shape.
* **Brightness.** Start with `--gain 1` and adjust by eye. Native power is gain × energy × 2^exposure, divided by 100 for local lamps. Exposure defaults to zero when unavailable. The divisor is an artistic scale. Strikeframe adds light to the existing stage using finite local reach, its own falloff and surface response. Expect differences from Cycles and no photometric match. Linear RGB tints become 8-bit sRGB hex. Blender 5 temperature maps to native `kelvin`. Diffuse and specular factors pass through.
* **Narrow spots.** [Blender spot energy](https://docs.blender.org/api/5.0/bpy.types.SpotLight.html) describes the lamp before limiting the beam. After conversion, Strikeframe concentrates the light as the cone narrows, multiplying intensity by 1–4×. Lower that lamp's `power` to compensate.
* **Shadows.** `--shadow` sets native strength from 0 (default, cheapest) to 1 on shadow-enabled lamps. Radius or sun angle controls softness. The lights need a receiver. They create no visible bulb or fog beam.

Use 1–32 directly linked, viewport-visible, render-enabled lamps in the active view layer. Keep visibility, lamp type and RGB tint fixed through a bake. Animate energy for fades. Use the default emission shader, normalized power, orthogonal transforms without reflections and uniform scale on circular spots. Leave instances, world lighting, custom shaders, light linking and render-only evaluation in Blender. The helper checks native limits before publishing, including ±128 for coordinates, 0–64 for power and range, 0–16 for radius, 1–175° for cone, 0–45° for sun angle, 1800–12000 K and 1 MiB for the scene. See [Blender light settings](https://docs.blender.org/manual/en/latest/render/lights/light_object.html) and `fx spec light.type`.
