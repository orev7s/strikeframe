# Bring a model into the effect

Use a **local binary glTF 2.0 file** for named parts, rigid animation, colored materials and painted surfaces. A geometry-only Wavefront OBJ also works. Strikeframe reads the asset in Rust and renders on the CPU. Modeling applications can be closed during preview and export.

From the project root, inspect the original cut-stone demo, then look at the hit and try a new angle.

```sh
fx asset-info examples/mesh/jewel.glb
fx check examples/mesh/ascension.fx
fx frame examples/mesh/ascension.fx -a hit -o jewel.png
fx frame examples/mesh/ascension.fx -a hit --reverse -o back.png
fx compare examples/mesh/ascension.fx -a hit -s relic.pitch=28 -s relic.roll=-20 -s relic.rim=.8 -o angles
fx render examples/mesh/ascension.fx --samples 3 -o ascension.avi
```

The demo lives in its own folder. Keep the GLB beside the scene when copying it. `fx asset-info PATH` uses the render loader and reports file bytes, transformed bounds, center, scale for `radius=1`, vertex and triangle counts, degenerate triangles skipped, materials in use and up to 32 part names with triangle counts. GLB counts include each visible node instance. The demo combines 3,292 triangles in four parts, including two instances of one fin. `fx check` and the file-writing step of `fx patch` also validate mesh data.

## Time a Blender clip to an impact

Watch [Sunwing with sound](../showcase/sunwing.mp4) or open [the contact frame](../showcase/sunwing.png). The [GLB](../examples/mesh/sunwing.glb) contains the painted wings, four independent hinges and a moving parent. The [scene](../examples/mesh/sunwing.fx) sets the angle, lights, sparks, floor pattern and eight sound cues. Copy those two files together.

```sh
fx asset-info examples/mesh/sunwing.glb
fx spec mesh.clip,mesh.rate
fx frame examples/mesh/sunwing.fx -a hit-4f -o folded.png
fx frame examples/mesh/sunwing.fx -a hit --samples 3 -o sunwing.png
fx frame examples/mesh/sunwing.fx -a hit --reverse -o reverse.png
fx render examples/mesh/sunwing.fx --samples 12 --shutter .42 -o sunwing.mp4
```

MP4 needs FFmpeg. Use `-o sunwing.avi` for a native movie with audio.

1. **Find the clip.** The `clips` list reports `index`, `name`, `duration_s` and `channels`. Sunwing has one 1.6 s clip named `Unfurl` with seven channels. A mesh plays its first clip automatically. Select one with `clip=0` or `clip=Unfurl`. Quote names containing spaces. A digits-only selector always means a zero-based index. `clip=off` uses the exported rest pose. Names must match exactly and be unique. Use the index for unnamed, reserved or duplicate names.
2. **Align the pose.** The wings open at Blender frame 24, 800 ms into this 30 fps clip starting at frame 0. The layer uses `at=hit-800ms dur=1.6s` and the snap uses `at=hit`. To move both four frames later, run `fx audio examples/mesh/sunwing.fx -s hit.at=34f -o later.wav` and use the same override on a frame or movie. For double-speed flight with the same contact time, set `-s flight.rate=2 -s flight.at=hit-400ms -s flight.dur=800ms`.
3. **Export your own.** In Blender, put each origin on its hinge and keyframe the objects and their parent. For this [Blender 4.3 glTF export](https://docs.blender.org/manual/en/4.3/addons/import_export/scene_gltf2.html#animations), use GLB, enable Animations, choose **Active actions merged** and set the merged name. Enable **Limit to Playback Range** and **Always Sample Animations** with a sampling rate of 1 frame. To fit the model around a specific pose, go to that frame and enable **Use Current Frame as Object Rest Transformations**. Sunwing uses the open pose. Verify all expected channels appear together with `fx asset-info`.

Each shutter sample evaluates the clip at `(scene time − at) × rate` in seconds. A track holds its first value until the first timestamp and its last value after the final key. `dur` controls visibility, default 1 s, so set it explicitly for longer clips. The center and scale come from the rest pose once. Moving parts can travel outside those bounds. Layer curves still move the entire result. A mesh's own `spill` stays at the layer anchor. Use a separate animated light for a moving lamp.

The [glTF animation reader](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#animations) accepts float translation and scale vectors and XYZW rotation quaternions. It supports STEP, LINEAR with shortest-arc quaternion interpolation, and CUBICSPLINE with time-scaled tangents and normalized rotations. Unkeyed properties keep their node defaults. A targeted node must use local transforms without a matrix. Keep scales nonzero throughout. Invalid keys fail inspection and a singular interpolated pose fails at render time.

Use tightly packed, nonsparse float accessors. Times in seconds must increase strictly within 0–3,600 and include matching accessor minimum and maximum. Each asset supports 64 clips, 256 bytes per name, 4,096 channels total, 4,096 samplers per clip and 131,072 output elements including tangents and repeated channel uses. All clips are validated even with `clip=off`. Export rigid objects without skins, shape keys or compression. Each layer plays one clip without looping or blending.

## Paint a prop in Blender

The folding fan has a red sun on its front, a crescent moon on its back and an off-center silk tassel. Both faces share one embedded PNG. Their UVs jump at the edge so each side samples a different painting. Either camera can inspect the folds.

```sh
fx asset-info examples/mesh/tidefan.glb
fx check examples/mesh/tidefan.fx
fx frame examples/mesh/tidefan.fx -a hit --samples 3 -o sun.png
fx frame examples/mesh/tidefan.fx -a hit --reverse --samples 3 -o moon.png
fx frame examples/mesh/tidefan.fx -a hit+2f --transparent -o spray.png
```

1. Unwrap the model on its first UV map. Connect the **Color** output of an sRGB PNG Image Texture to **Base Color** on the Principled BSDF. Leave alpha disconnected. Bake Mapping node transforms into the UVs.
2. Export **glTF Binary (.glb)** with UVs, materials and images enabled. Use PNG, opaque surfaces and no compression. For this static example disable animation export. Only the GLB and scene travel together.
3. Run `fx asset-info model.glb`. The `textures` object reports distinct embedded image ranges, up to 32 pixel sizes in width-height order, decoded bytes and textured triangles. The fan has one 384×448 image and 80 textured triangles out of 960. If colors look weak, check the base factor, vertex colors and layer tint. To test your own model next to the scene, add `-s fan.path=model.glb` to either frame command.

The reader uses `TEXCOORD_0` as float VEC2 or normalized unsigned 8/16-bit VEC2. The origin is the upper left. Keep UVs finite and within ±10⁸. Opaque shading ignores image and material alpha. The renderer converts sRGB texels to linear light before filtering and multiplies by the linear base factor, vertex RGB and layer tint. Emissive color is independent of the map. Use layer opacity to fade the whole object.

Each axis can repeat, mirror or clamp to the edge. The default is repeat with bilinear filtering. Nearest and linear magnification and minification may differ. There are no mipmaps. Mipmap modes use the corresponding nearest or linear filter at full resolution, so fine patterns can shimmer at a distance. See the [glTF sampler rules](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#samplers).

Only still PNGs embedded in GLB buffer views are accepted. Export without external files, data URIs, JPEG, animated PNG, additional map types, texture transforms or extra UV sets referenced by materials. Each GLB can declare 128 images, 1,024 textures and 1,024 samplers. Keep each PNG within 4,096 pixels per axis and all distinct images within 16,777,216 pixels combined. The active mesh layers in one sample can use 128 MiB of decoded texture data. Instances of the same cached asset share their images.

## A minimal moving emitter

Save this next to `jewel.glb` as `turn.fx`. Run `fx frame turn.fx -a hit --transparent -o isolated.png`. Replace the path with your model or use `-s relic.path=my.obj`. Quotes work for paths with spaces.

```text
scene Turn dur=2s fps=60 size=900x600 seed=17
mark hit 1s
mesh relic path=jewel.glb pos=center at=hit-800ms dur=1.6s radius=~0,1.3,1.3,0 y=0,1.5,1.4,0 angle=20,320 pitch=-18 roll=5,-12 rim=.35 count=160 speed=4 accent=#ffc961 fade_out=140ms
light arc at=hit-400ms dur=900ms pos=0,2,1 x=-1,1 color=#43daca radius=3 power=2
flash tip at=hit pos=0,3.5,0 radius=.4 color=#ffc961
sfx lock metal at=hit dur=680ms gain_db=-8
```

Use `fx spec mesh` for the short key list. To compare against a neutral import, set `count=0`, `rim=0`, `spill=0` and mute the other effects. For a paint layer confined to the visible model, add `field glaze expr=1 pos=center radius=6 mask=relic bias=8 color=#45fbb0 opacity=.12 dur=2s` after the mesh. Bias here pulls a flat overlay forward so it reaches the faces selected by the matte.

## Fit and motion

| Control | Behavior and defaults |
| --- | --- |
| `path` | Required. Local path relative to the scene file, or the working directory for stdin. Jobs snapshot it with the scene. |
| `clip` | First GLB clip by default. Set a zero-based index, unique name or `off` for rest pose. |
| `rate` | Clip playback multiplier .125 to 8, default 1. Independent of layer curves and spark launch speed. |
| `pos`, `x y z` | Default center is `0,1,0`. Offsets move the whole asset in world units, Y up. |
| `radius` | Half the longest side of the transformed bounding box, default 1. The loader centers the whole asset and uniformly scales it before layer rotation. A value of 1 gives a two-unit span, the height of one capsule. |
| `angle pitch roll` | Degrees, initially 0. Rotate about local Z (roll), then X (pitch), then Y (angle). Use unwrapped values such as `angle=0,720` to turn twice. |
| `color power` | White tint, power 1. Tint multiplies base and emissive color. Power scales surface radiance, rim and spark brightness. |
| `accent rim spill` | Accent defaults to #fffaff. `rim` adds grazing-angle emission from 0 to 64. `spill` sets local light strength from 0 to 32, with range 2.6 times radius. Both start at 0. |
| `count speed gravity width` | Total surface spark births across the layer, 0 to 20,000, default 0. Launch speed defaults to 3 units/s, downward gravity to 2 units/s² and width to .022 units. |
| `force` | Default 1. The square root scales radius and brightness. Zero disables the layer. |
| `opacity fade_in fade_out` | Default opaque. Fade the nearest visible surface of each mesh layer once. Internal faces remain hidden. |
| `bias` | Default 0. Positive values allow the mesh to cross a stage occluder by that view depth. Effects have their own biases. For strict occlusion use `bias=0` on the effect. |

Animate `x y z radius angle pitch roll power opacity rim width` with the normal curve syntax. Times run from 0 to 1 within the layer. Prefix the whole curve with `~` to ease between keys. A fixed seed and particle index pick a face in proportion to its rest area, then a uniform point on that triangle. The renderer samples the point, surface normal and motion at birth, including the selected clip and its parents. Scaling one part during a clip leaves the distribution of births across parts unchanged. Sparks keep flying after the model rotates away. Previews at arbitrary times need no simulation warm-up.

## Depth, light and masks

At each shutter sample, mesh geometry draws before other effects. Four subpixel depth tests resolve edges, intersections and self-occlusion. Triangles crossing the near plane are clipped. World positions, normals, colors and UVs use perspective-correct interpolation. Positive linear view depth is compared with the stage floor and cast. Fading overlapping mesh layers composite front to back. Other effects use the resolved depth and coverage of each visible surface. Their existing depth offsets still apply. Transparent and solid exports omit implicit stage occlusion and keep mesh occlusion.

Lights, including spill from other effects, use visible mesh positions and normals as well as stage surfaces. Static material shading approximates the stage key, reflections and edge light. Set mesh `power=0` to light the model with [studio lights](lighting.md) alone. Set `shadow=1` on a typed light to cast shadows from the animated geometry. Mesh layers use `blend=over` and can take `mask=actor|target|cast|floor` or the inverted form. Later effects can use `mask=relic` or `mask=!relic`. This matte contains only the visible surface coverage after depth and opacity, excluding sparks and spill. Mesh geometry cannot depend on an earlier effect's matte.

## Export profile and limits

- Export an uncompressed **GLB** with one embedded buffer. Use opaque materials, optionally with vertex colors and an embedded base color PNG. Bake deformation into the mesh. Disable skinning, morph targets and compression. Use the default scene or the first scene if no default is set. Without scenes, root nodes are used. The reader follows children, node TRS or affine matrices, inverse-transpose normals and reflected winding. Positions and normals are float VEC3. Indexed or unindexed triangle lists, interleaved attributes and unsigned 8/16/32-bit indices work. `COLOR_0` accepts float or normalized unsigned 8/16-bit RGB(A). Opaque shading uses RGB, metallic and roughness factors, emissive color, optional `KHR_materials_emissive_strength` up to 64 and double-sided flags. Unused UVs, tangents, cameras and extra attributes have no visual effect. Other declared extensions, sparse geometry accessors and unsupported material modes produce errors. See the [Khronos glTF 2.0 specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html) for the interchange format.
- For **OBJ**, turn off material export and triangulate complex faces. The standalone reader accepts UTF-8 text, `v x y z` with optional linear RGB in 0–1, `vn`, `vt`, `o`, `g`, positive and relative negative face indices, and simple convex or concave polygons up to 256 corners. It validates UV indices and uses two-sided shading. Explicit normals control smoothing. Missing normals produce flat facets regardless of smoothing groups. `mtllib` and `usemtl` report an error. Use GLB to retain materials.
- **Exporter notes.** For Blender, use the GLB settings above or disable material export in OBJ. For Sculta, export GLB or OBJ directly. GLB keeps colored parts. Avoid a second axis conversion with `sculta convert --to-up y`, since the rotated OBJ can still declare Z up. The OBJ header `# up: Z` is honored before the first position or normal, rotating both from (x, y, z) to (x, z, −y). An OBJ without this declaration is read as Y up. Concave notches are triangulated in the face plane. Export triangles for self-intersecting or nonplanar faces.
- File limit 32 MiB, GLB JSON 4 MiB, 4,096 nodes, meshes and parts, 64 hierarchy levels, 1,024 materials, 750,000 vertices, 250,000 triangles after instancing. Coordinates must be finite and within ±10⁸. Zero-area faces are skipped. Empty meshes fail. Per shutter sample the limits are 16 visible mesh layers, 500,000 input faces, 4 million triangle-to-tile references and 9 million visible surface pixels across layers. An additional raster budget bounds extreme overdraw.
- Warm sessions cache geometry, clips, the sampling distribution and decoded images. Recently written files are checked against their bytes to catch rapid same-size edits. The cache clears at 16 assets, 500,000 stored faces, 64 MiB of retained source bytes or 128 MiB of decoded texture data. An asset change takes effect on the next frame. No files referenced inside another asset are opened.
