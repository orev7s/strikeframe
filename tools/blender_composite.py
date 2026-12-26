"""Run in Blender 4.3.2 or 5.2.3 with -- LAYERS_DIR NEW.blend [MIX.wav]. See docs/blender.md."""

import json
import os
from pathlib import Path
import sys
import tempfile
import wave

import bpy


def sequence(root):
    data = json.loads((root / "manifest.json").read_text(encoding="utf-8"))
    if data.get("version") != 1 or data.get("sequence") is not True:
        raise ValueError("Use fx layers --all-frames or --frames FIRST..LAST, not -a picks")
    if data["alpha"] != "premultiplied" or data["color_space"] != "Linear Rec.709":
        raise ValueError("Expected premultiplied Linear Rec.709 EXRs from fx layers")
    frames = data["frames"]
    if not frames or not 1 <= data["fps"] <= 240:
        raise ValueError("Expected a nonempty sequence at 1–240 fps")
    first, count = frames[0]["index"], len(frames)
    timing = data["blender"]
    if (first < 0 or data["frame_count"] != count or timing["frame_duration"] != count
            or timing["frame_start"] != first + 1 or timing["frame_offset"] != first - 1):
        raise ValueError("Inconsistent Blender sequence timing in manifest.json")
    for i, entry in enumerate(frames, first):
        for name in ("base", "bloom"):
            path = f"{name}/{i:05}.exr"
            if entry["index"] != i or entry[name] != path or not (root / path).is_file():
                raise ValueError(f"Expected contiguous sequence including {root / path}")
    return data


def build(root, output, wav=None):
    if output.suffix != ".blend" or os.path.lexists(output):
        raise ValueError(f"Choose a new .blend path, refusing to write {output}")
    data = sequence(root)
    timing = data["blender"]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    render = scene.render
    render.resolution_x, render.resolution_y = data["size"]
    render.resolution_percentage = 100
    render.fps, render.fps_base = data["fps"], 1
    render.compositor_device = "CPU"  # Keep headless renders independent of a graphics context.
    render.use_sequencer = False  # The audio strip must not replace compositor output.
    render.use_overwrite = False
    render.dither_intensity = 0
    render.filepath = "//preview/"
    scene.view_settings.view_transform = "Standard"
    scene.frame_start = timing["frame_start"]
    scene.frame_end = scene.frame_start + timing["frame_duration"] - 1
    blender5 = bpy.app.version[0] == 5
    if blender5:
        tree = bpy.data.node_groups.new("Strikeframe", "CompositorNodeTree")
        scene.compositing_node_group = tree
        tree.interface.new_socket(name="Image", in_out="OUTPUT", socket_type="NodeSocketColor")
    else:
        scene.use_nodes = True
        tree = scene.node_tree
        tree.nodes.clear()

    def relative(path):
        return "//" + Path(os.path.relpath(path, output.parent)).as_posix()

    def node(kind, label, x, y):
        n = tree.nodes.new(kind)
        n.location = x, y
        n.name = n.label = label
        n.width = 190
        return n

    mix_type = "ShaderNodeMixRGB" if blender5 else "CompositorNodeMixRGB"
    mix = node(mix_type, "Bloom strength", -190, 120)
    mix.blend_type = "ADD"
    mix.use_alpha = mix.use_clamp = False
    mix.inputs[0].default_value = 1
    for i, name in enumerate(("base", "bloom")):
        path = root / data["frames"][0][name]
        image = bpy.data.images.load(str(path))
        if list(image.size) != data["size"] or not image.is_float:
            raise ValueError(f"Expected a float EXR at the manifest resolution in {path}")
        image.source = "SEQUENCE"
        image.filepath = relative(path)
        image.colorspace_settings.name = "Linear Rec.709"
        image.alpha_mode = "PREMUL"
        source = node("CompositorNodeImage", name.title(), -480, 310 - i * 500)
        source.image = image
        source.frame_duration = timing["frame_duration"]
        source.frame_start = timing["frame_start"]
        source.frame_offset = timing["frame_offset"]
        source.use_auto_refresh = True
        tree.links.new(source.outputs[0], mix.inputs[1 + i])

    over = node("CompositorNodeAlphaOver", "Over background", 80, 160)
    if blender5:
        over.inputs["Straight Alpha"].default_value = False
        background, foreground = over.inputs["Background"], over.inputs["Foreground"]
        output_node = node("NodeGroupOutput", "Composite", 350, 160)
    else:
        over.use_premultiply = False
        over.premul = 0
        background, foreground = over.inputs[1], over.inputs[2]
        output_node = node("CompositorNodeComposite", "Composite", 350, 160)
    background.default_value = (0.022, 0.038, 0.078, 1)
    tree.links.new(mix.outputs[0], foreground)
    tree.links.new(over.outputs[0], output_node.inputs[0])

    if wav:
        with wave.open(str(wav), "rb") as audio:
            if ((audio.getframerate(), audio.getnchannels(), audio.getsampwidth()) != (48000, 2, 3)
                    or abs(audio.getnframes() - data["duration_s"] * 48000) > 1):
                raise ValueError("Use the full stereo WAV from fx audio or fx sequence --wav")
        editor = scene.sequence_editor_create()
        strips = editor.strips if blender5 else editor.sequences
        strip = strips.new_sound("Mix", str(wav), 1, 1)
        strip.sound.filepath = relative(wav)

    hit = scene.frame_start
    for name, seconds in data["marks"].items():
        frame = 1 + round(seconds * render.fps)
        scene.timeline_markers.new(name, frame=frame)
        if name == "hit" and scene.frame_start <= frame <= scene.frame_end:
            hit = frame
    scene.frame_set(hit)
    # Keep links relative to the destination. Publish only a complete, new file.
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        staged = Path(tmp) / "composite.blend"
        bpy.ops.wm.save_as_mainfile(filepath=str(staged), copy=True, relative_remap=False)
        os.link(staged, output)
    print(f"Created {output} (frames {scene.frame_start}-{scene.frame_end} at {render.fps} fps)")


if __name__ == "__main__":
    if bpy.app.version not in {(4, 3, 2), (5, 2, 3)}:
        raise RuntimeError("This helper targets Blender 4.3.2 and 5.2.3. "
                           "See docs/layers.md for manual setup.")
    end = sys.argv.index("--") if "--" in sys.argv else len(sys.argv)
    flags = set(sys.argv[:end])
    if (not bpy.app.background or bpy.data.filepath or "--factory-startup" not in flags
            or not flags.intersection({"-Y", "--disable-autoexec"})
            or flags.intersection({"-y", "--enable-autoexec"})):
        raise RuntimeError("Start Blender with -b --factory-startup -Y and no .blend input")
    args = sys.argv[end + 1:]
    if len(args) not in (2, 3):
        raise ValueError("Expected -- LAYERS_DIR NEW.blend [MIX.wav]")
    build(*(Path(arg).absolute() for arg in args))
