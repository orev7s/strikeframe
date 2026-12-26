"""Export evaluated Blender lamps to a new, standalone Strikeframe scene. See docs/blender-lights.md."""

import argparse
import json
import math
import os
from pathlib import Path
import re
import sys
import tempfile

import bpy


def limit(name, value, lo, hi):
    if not lo <= value <= hi or not math.isfinite(value):
        raise ValueError(f"{name} must be finite in {lo}..{hi}, got {value:g}")
    return value


def srgb(value):
    x = limit("linear RGB", value, 0, 1)
    y = 12.92 * x if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055
    return f"{round(255 * y):02x}"


def lamps(layer):
    if layer.exclude or layer.collection.hide_render:
        return
    for obj in layer.collection.objects:
        if obj.type == "LIGHT" and not obj.hide_render and obj.visible_get():
            yield obj
    for child in layer.children:
        yield from lamps(child)


def plain_light(data):
    # 5.2 creates a node tree even on a brand new lamp.
    if not data.node_tree or (bpy.app.version[0] == 4 and not data.use_nodes):
        return True
    tree = data.node_tree
    if len(tree.nodes) != 2 or len(tree.links) != 1:
        return False
    link = tree.links[0]
    node = link.from_node
    return (node.type == "EMISSION" and not node.mute and not link.is_muted
            and link.to_node.type == "OUTPUT_LIGHT" and not link.to_node.mute
            and tuple(node.inputs["Color"].default_value[:3]) == (1, 1, 1)
            and node.inputs["Strength"].default_value == 1)


def disk_radius(data, sx, sy, args, warnings):
    if abs(data.spread - math.pi) > 1e-5:
        raise ValueError("use a 180 degree area spread")
    width = data.size * sx
    height = (data.size_y if data.shape in {"RECTANGLE", "ELLIPSE"} else data.size) * sy
    if data.shape != "DISK" or not math.isclose(width, height, rel_tol=1e-5):
        if not args.equal_area:
            raise ValueError("use a round disk or opt into --equal-area")
        warnings.add("Approximated noncircular areas as equal-area disks")
    area = width * height
    if data.shape in {"DISK", "ELLIPSE"}:
        area *= math.pi / 4
    return math.sqrt(area / math.pi)


def stage(xyz):
    x, y, z = xyz
    return x, z, -y


def degrees(radians):
    # Blender stores radians as float32. Check limits at the exported precision.
    return float(f"{math.degrees(radians):.7g}")


def sample(obj, args, warnings):
    data = obj.data
    if not plain_light(data) or not getattr(data, "normalize", True):
        raise ValueError("use the default emission shader and normalized power")
    kind = data.type.lower()
    matrix = obj.matrix_world
    pos = stage((v - o) * args.scale for v, o in zip(matrix.translation, args.origin))
    fields = dict(type=kind, pos=pos)
    if kind != "point":
        x, y, z = matrix.to_3x3().col
        sx, sy, sz = x.length, y.length, z.length
        if (min(sx, sy, sz) < 1e-7 or x.cross(y).dot(z) < .99999 * sx * sy * sz):
            raise ValueError("remove shear, reflection or collapsed scale from the lamp transform")
        if kind == "spot" and (data.use_square or max(sx, sy, sz) > min(sx, sy, sz) * 1.00001):
            raise ValueError("use a circular spot with uniform world scale")
        fields["to"] = tuple(p - a / sz for p, a in zip(pos, stage(z)))
    for point in ("pos", "to"):
        for value in fields.get(point, ()):
            limit(point, value, -128, 128)
    fields["color"] = "#" + "".join(srgb(c) for c in data.color)
    energy = limit("energy", data.energy, 0, math.inf) * 2 ** getattr(data, "exposure", 0.)
    power = energy * args.gain / (1 if kind == "sun" else 100)
    fields["power"] = limit("power (adjust --gain)", power, 0, 64)
    fields["kelvin"] = limit("kelvin", data.temperature if getattr(data, "use_temperature", False)
                             else 6500, 1800, 12000)
    fields["diffuse"] = limit("diffuse", data.diffuse_factor, 0, 4)
    fields["specular"] = limit("specular", data.specular_factor, 0, 4)
    fields["shadow"] = args.shadow if data.use_shadow else 0
    if kind == "sun":
        fields["angle"] = limit("angle", degrees(data.angle), 0, 45)
    else:
        radius = disk_radius(data, sx, sy, args, warnings) if kind == "area" else data.shadow_soft_size
        fields["size"] = limit("size", radius * args.scale, 0, 16)
        fields["range"] = limit("range", data.cutoff_distance * args.scale
                                if data.use_custom_distance else args.range, 0, 64)
        if kind == "spot":
            fields["cone"] = limit("cone", degrees(data.spot_size), 1, 175)
            fields["feather"] = limit("feather", data.spot_blend, 0, 1)
    return fields


def number(value):
    return f"{value:.7g}" if value else "0"


def track(values):
    keys = [number(v) for v in values]
    if len(set(keys)) == 1:
        return keys[0]
    # N frames span N intervals. Hold the last sample through the final interval.
    if len(keys) < 128:
        return ",".join(keys + keys[-1:])
    return ",".join(f"{i / len(keys):.9g}:{v}" for i, v in enumerate(keys))


def row(name, frames, duration):
    fields = {"dur": duration}
    defaults = dict(kelvin=6500, diffuse=1, specular=1, shadow=0)
    for key, first in frames[0].items():
        values = [frame[key] for frame in frames]
        if key in {"type", "color"}:
            if any(v != first for v in values):
                raise ValueError(f"{name}: animated {key} needs separate exports")
            fields[key] = first
        elif key in {"pos", "to"}:
            fields[key] = ",".join(map(number, first))
            for axis, base, samples in zip("xyz", first, zip(*values)):
                offsets = track(v - base for v in samples)
                if offsets != "0":
                    fields[("aim_" if key == "to" else "") + axis] = offsets
        elif not all(v == defaults.get(key) for v in values):
            fields[key] = track(values)
    return f"light {name} " + " ".join(f"{k}={v}" for k, v in fields.items())


def bake(args, scene, start, end):
    original = scene.frame_current, scene.frame_subframe
    rig, warnings = {}, set()
    try:
        for frame in range(start, end + 1):
            if args.frames is not None:
                scene.frame_set(frame)
            graph = bpy.context.evaluated_depsgraph_get()
            objects = set(lamps(bpy.context.view_layer.layer_collection))
            if not 1 <= len(objects) <= 32:
                raise ValueError("Expected 1..32 visible, render-enabled lights in the active view layer")
            if rig and objects != rig.keys():
                raise ValueError("Keep lamp visibility fixed and animate energy instead")
            for obj in sorted(objects, key=lambda o: o.name_full):
                try:
                    values = sample(obj.evaluated_get(graph), args, warnings)
                    samples = rig.setdefault(obj, [])
                    if samples and "to" in values:
                        previous = samples[-1]
                        axes = zip(values["to"], values["pos"], previous["to"], previous["pos"])
                        dot = sum((a - b) * (c - d) for a, b, c, d in axes)
                        if dot < -.99999:
                            raise ValueError("opposing aims in adjacent frames, add an intermediate pose")
                    samples.append(values)
                except ValueError as error:
                    raise ValueError(f"{obj.name!r} frame {frame}: {error}") from None
    finally:
        if args.frames is not None:
            scene.frame_set(original[0], subframe=original[1])
    return rig, warnings


def export(args):
    path = args.output
    if path.suffix != ".fx" or os.path.lexists(path):
        raise ValueError(f"Choose a new .fx path, refusing to write {path}")
    limit("gain", args.gain, 0, math.inf)
    if limit("scale", args.scale, 0, math.inf) == 0:
        raise ValueError("--scale must be positive")
    limit("range", args.range, 0, 64)
    limit("shadow", args.shadow, 0, 1)
    scene = bpy.context.scene
    fps = scene.render.fps / scene.render.fps_base
    if not fps.is_integer() or not 1 <= fps <= 240:
        raise ValueError("Use an integer frame rate between 1 and 240 fps")
    start = end = scene.frame_current
    duration = "1s"
    if args.frames is not None:
        if not re.fullmatch(r"-?\d+\.\.-?\d+", args.frames):
            raise ValueError("Use --frames FIRST..LAST")
        start, end = map(int, args.frames.split(".."))
        count = end - start + 1
        if not (-1048574 <= start <= end <= 1048574 and count <= 128 and .01 <= count / fps <= 60):
            raise ValueError("Use 1..128 frames in Blender's frame range spanning 10ms..60s")
        duration = f"{count}f"

    rig, warnings = bake(args, scene, start, end)
    lines = [f"scene Rig fps={int(fps)} dur={duration}"]
    ids = []
    for obj, samples in rig.items():
        stem = "l_" + (re.sub("[^a-z0-9]+", "_", obj.name.lower()).strip("_")[:36] or "lamp")
        name, n = stem, 1
        while name in ids:
            n += 1
            name = f"{stem}_{n}"
        ids.append(name)
        lines.append(row(name, samples, duration))
    content = ("\n".join(lines) + "\n").encode("ascii")
    if len(content) > 1_048_576:
        raise ValueError("Scene exceeds 1 MiB. Reduce lights or frames")
    with tempfile.TemporaryDirectory(dir=path.parent) as folder:
        staged = Path(folder) / "lights.fx"
        staged.write_bytes(content)
        os.link(staged, path)
    print(json.dumps(dict(scene=str(path), ids=ids, fps=int(fps), frames=[start, end],
                          dur=duration, gain=args.gain, warnings=sorted(warnings)), separators=(",", ":")))


if __name__ == "__main__":
    if bpy.app.version not in {(4, 3, 2), (5, 2, 3)}:
        raise RuntimeError("Use Blender 4.3.2 or 5.2.3")
    end = sys.argv.index("--") if "--" in sys.argv else len(sys.argv)
    flags = set(sys.argv[:end])
    if (not bpy.app.background or "--factory-startup" not in flags
            or not flags.intersection({"-Y", "--disable-autoexec"})
            or flags.intersection({"-y", "--enable-autoexec"})):
        raise RuntimeError("Start Blender with -b --factory-startup --disable-autoexec")
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("output", type=Path, metavar="NEW.fx")
    parser.add_argument("--frames", metavar="FIRST..LAST")
    parser.add_argument("--gain", type=float, default=1.)
    parser.add_argument("--scale", type=float, default=1.)
    parser.add_argument("--origin", nargs=3, type=float, default=(0., 0., 0.), metavar=("X", "Y", "Z"))
    parser.add_argument("--range", type=float, default=8.)
    parser.add_argument("--shadow", type=float, default=0.)
    parser.add_argument("--equal-area", action="store_true")
    try:
        export(parser.parse_args(sys.argv[end + 1:]))
    except (ValueError, OSError, OverflowError) as error:
        raise SystemExit(f"Light export failed: {error}") from None
