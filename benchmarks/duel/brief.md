# Lantern

Make a two-second, silent game effect. A turquoise seal gathers at floor level. A copper impact throws out ten golden splinters and lifts a faceted stone through the rising seal. The stone catches the light, turns, settles and disappears. Prioritize crisp silhouettes, weight, an unmistakable strike and clean recovery. Open **poses.png** before authoring. It shows positions and proportions. Design your own light, surface response, texture of the glow, secondary motion and easing.

Use the supplied **plate.png** at native size throughout and the single shared **jewel.glb**. This is a dedicated empty product stage. No cast, camera moves, extra props, typography, cuts, global grade, audio or UI. Fixed 720 × 480, square pixels, 24 fps, exactly 48 opaque 8-bit sRGB PNGs numbered 00000.png through 00047.png. Sample on integer frames without shutter blur. Keep exposure and crop fixed. Deterministic CPU rendering only.

## Shared choreography

World coordinates use Y up. All centers have X = −0.56 and Z = −0.48. Each ring entry gives height and radius. Each jewel entry gives height, uniform scale and positive right-handed yaw about Y in degrees. A dash means invisible. Use continuous motion with these poses as landmarks. The star appears sharply on frame 16.

| Frame | Ring | Jewel | Action |
| --- | --- | --- | --- |
| 0–5 | — | — | Bare plate |
| 6–12 | .08, .92 at 12 | — | Grow from a pinprick |
| 16 | .16, 1.62 | 1.20, .32, −15 | Brightest flash at height 1.20 |
| 19 | .85, 2.65 | 1.85, .84, 12 | Flash nearly gone |
| 23 | 1.65, 3.18 | 2.50, 1, 53 | Crown pose, distinct facets |
| 28 | 1.97, 3.44 | 2.35, .96, 97 | Ring fading, sparks nearly gone |
| 34 | — | 1.85, .78, 131 | Jewel alone with dying light |
| 39 | — | 1.13, .40, 150 | Shrink and dim |
| 43–47 | — | — | Bare plate |

- Horizontal concentric seal with eight evenly spaced gaps, about 8° each, centered on multiples of 45° from +X. Bright mint core on a teal band about .09 units thick, slim inner echo at 87% radius. Use #27d6bf and #c9fff4 as display color targets. Readable foreshortening and depth where the stone overlaps the far lip. Ring gone by 32.
- Copper starburst #ff843c with pale gold heart. Long axis about 240 px tip to tip, rising 10° to screen right, shorter transverse rays. Flash gone by 22. About ten distinct gold #ffc061 tapered sparks fly radially in a broad flattened fan. At 23 aim for a spread about 370 × 240 px around (359,245), with varied lengths and slight fall. Gone by 31.
- Preserve the stone's silhouette, flat facets and neutral material. Add a soft grounding shadow just left of (360,323) with falloff as the stone rises. **Lighting cue** — a warm copper kick on the right facets at 16–19 hands off to a bright teal upper-left key by 23. Show the change with native lighting on the actual mesh. Preserve darker lower planes. Keep a restrained, localized pool of light on the floor. No broad white washes or persistent haze. Match the plate at rest to within one code value per channel.

## Camera and geometry

The public front camera in crates/stage/src/lib.rs is fixed. Use pinhole projection. Coordinates are continuous pixels from top left. The eye is (−10.23141164, 12.25130411, 11.91633781). Its right, up and forward unit vectors are (.76153831, 0, .64811990), (.35299140, .83867057, −.41476349) and (.54355909, −.54463904, −.63867976). Focal length 1033.667368 px. Principal point (394.736842, 233.052632). Floor, flash and crown jewel centers project to (359.89,322.60), (358.70,271.45) and (357.32,211.95).

For a Z-up host map each vector and position (x,y,z) to (x,−z,y). Camera columns are right, up, negative forward. Horizontal sensor 36 mm, lens 51.683368 mm, shift X −.048245614, shift Y −.009649123. The GLB is already centered, 2 units tall, 1.2 wide and deep, without animation, textures, lights or emission. The glTF importer handles axis conversion. Scale 1 equals mesh radius 1.

## Delivery

Work independently from scratch in one editable source. Use only native procedural geometry, particles, shading, lighting and compositor features in the assigned engine. Native mathematical shaders are fine. No pixel drawing, image processing scripts, external renderers, borrowed scenes, presets, example code or generated assets. Use only the two shared inputs with paths relative to your source. Do not load the pose sheet into the scene or access the other entry. Keep the source understandable and disclose sampling choices.

- Strikeframe release uses shot.fx, the front view and the shared plate at default placement. Final command `fx sequence shot.fx -o OUT`.
- Blender 5.2.3 uses shot.py, Cycles CPU and CPU compositor, four threads. Final command `blender -b --factory-startup --disable-autoexec --python-exit-code 1 -t 4 -P shot.py -- OUT`. Support optional space-separated frame numbers after OUT for proofs. Create OUT if missing. Include scene construction in every process.

Inspect native renders during creation, through transitions and after corrections. Complete a final fresh proof on the frozen source covering at least 0, 12, 16, 19, 23, 28, 34, 39 and 47. A separate observer renders the full sequences. Before seeing the other entry or timing results, rate **discovery**, **authoring**, **iteration** and **overall usability** out of 10 each. Include one concrete reason per score, including any friction. Use 1 for blocked, 5 for substantial workarounds and 10 for effortless. These are personal observations about this assignment.
