"""Make the shared inputs and six-pose design sketch. No renderer or scene input."""
import argparse
import json
import math
import struct
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

W, H = 720, 480
EYE = np.array([-10.23141164, 12.25130411, 11.91633781])
RIGHT = np.array([0.76153831, 0, 0.64811990])
UP = np.array([0.35299140, 0.83867057, -0.41476349])
FWD = np.cross(UP, RIGHT)
FOCAL = 1033.667368
CENTER = np.array([394.736842, 233.052632])


def anchor(y):
    return np.array([-.56, y, -.48])


def project(p):
    d = np.asarray(p) - EYE
    return CENTER + (d @ np.stack([RIGHT, -UP], 1)) * (FOCAL / (d @ FWD))[..., None]


def floor():
    # Continuous matte stage, viewed through the competition camera.
    v, u = np.mgrid[.5:H, .5:W]
    rays = (FWD + (u - CENTER[0])[..., None] / FOCAL * RIGHT
            - (v - CENTER[1])[..., None] / FOCAL * UP)
    p = EYE - EYE[1] * rays / rays[..., 1:2]
    x, z = p[..., 0], p[..., 2]
    shade = np.exp(-((x - .4) ** 2 + (z + .5) ** 2) / 85)
    value = 15 + 37 * shade + 6 * (v / H) ** 2
    value -= 3 * ((u - 360) / 360) ** 2
    # Antialiased major lines with center marks and short edge ticks.
    a, b = abs((x + 1) % 2 - 1), abs((z + 1) % 2 - 1)
    for q, r in ((a, b), (b, a)):
        weight = np.exp(-((q / .019) ** 2))
        tick = np.exp(-(((1 - r) / .018) ** 2)) * ((q < .07) | (q > .90))
        value += (7 * weight + 11 * tick) * shade
    rgb = np.stack([value * .91, value * 1.03 + 2, value * 1.16 + 6], 2)
    return Image.fromarray(np.rint(rgb).astype('uint8'))


def jewel():
    # A faceted lantern cut, seven horizontal courses, flat normals.
    bands = []
    for h, r, turn in [(-1, 0, 0), (-.19, .53, 0), (-.095, .60, 0),
                       (.05, .60, 0), (.18, .51, 0), (.76, .27, .5), (1, 0, 0)]:
        a = (np.arange(8) + turn) * math.pi / 4
        bands.append(np.stack([r * np.cos(a), h + 0 * a, r * np.sin(a)], 1))
    faces = []
    for low, high in zip(bands, bands[1:]):
        for i in range(8):
            for tri in [[low[i-1], high[i-1], low[i]], [high[i-1], high[i], low[i]]]:
                a, b, c = tri
                if np.linalg.norm(np.cross(b-a, c-a)) > .0001:
                    faces.append(tri)
    return np.array(faces)


def glb(faces):
    n = np.cross(faces[:, 1] - faces[:, 0], faces[:, 2] - faces[:, 0])
    assert np.all((n * faces.mean(1)).sum(1) > 0)
    norms = n / np.linalg.norm(n, axis=1, keepdims=True)
    points = faces.reshape(-1, 3).astype('<f4')
    data = points.tobytes() + norms.repeat(3, axis=0).astype('<f4').tobytes()
    model = dict(asset=dict(version='2.0'), scene=0, scenes=[dict(nodes=[0])],
                 nodes=[dict(mesh=0, name='Lantern')],
                 meshes=[dict(primitives=[dict(attributes=dict(POSITION=0, NORMAL=1), material=0)])],
                 materials=[dict(name='Porcelain', pbrMetallicRoughness=dict(
                     baseColorFactor=[.54, .59, .61, 1], metallicFactor=.22, roughnessFactor=.3))],
                 buffers=[dict(byteLength=len(data))],
                 bufferViews=[dict(buffer=0, byteOffset=i*points.nbytes, byteLength=points.nbytes)
                              for i in range(2)],
                 accessors=[dict(bufferView=i, componentType=5126, type='VEC3', count=len(points))
                            for i in range(2)])
    model['accessors'][0].update(min=points.min(0).tolist(), max=points.max(0).tolist())
    meta = json.dumps(model, separators=(',', ':')).encode()
    meta += b' ' * (-len(meta) % 4)
    return (struct.pack('<4sIIII', b'glTF', 2, 28 + len(meta) + len(data), len(meta), 0x4E4F534A)
            + meta + struct.pack('<I4s', len(data), b'BIN\0') + data)


# Storyboard thumbnails only. These are six discrete poses, not sampled motion.
# frame, label, ring (height, radius), stone (height, radius, yaw), burst, sparks
POSES = [
    (0, 'Rest', None, None, 0, 0),
    (12, 'Gather', (.08, .92), None, 0, 0),
    (16, 'Strike', (.16, 1.62), (1.20, .32, -15), 1, .52),
    (19, 'Lift', (.85, 2.65), (1.85, .84, 12), .26, .78),
    (23, 'Crown', (1.65, 3.18), (2.50, 1, 53), 0, 1),
    (34, 'Settle', None, (1.85, .78, 131), 0, 0),
]


def storyboard(base, faces):
    w, h, gap = 480, 320, 16
    sheet = Image.new('RGB', (3*w + 4*gap, 2*h + 3*gap + 112), '#10151d')
    ink = ImageDraw.Draw(sheet)
    label = ImageFont.load_default(size=17)
    ink.text((gap, 11), '01    /    LANTERN     +     Pose guide     ·     24 fps', '#e3efee',
             font=ImageFont.load_default(size=22))
    ink.text((sheet.width-gap, 16), 'Geometry only    /    develop your own light and bloom',
             '#a6babf', anchor='ra', font=label)
    for i, (f, name, ring, gem, burst, sparks) in enumerate(POSES):
        scale = 2
        tile = base.resize((W*scale, H*scale))
        pen = ImageDraw.Draw(tile, 'RGBA')

        def poly(p, color):
            pen.polygon([tuple(v) for v in np.asarray(p) * scale], fill=color)

        def arc(height, radius, t, width, color):
            def circle(r):
                return project(anchor(height) + r * np.stack([np.cos(t), 0*t, np.sin(t)], 1))
            poly(np.concatenate([circle(radius + width/2), circle(radius - width/2)[::-1]]), color)

        if gem:
            center = project(anchor(0))
            t = np.linspace(0, math.tau, 100)
            for radius in range(6, 43, 3):
                poly(center + np.stack([radius * np.cos(t) - 9, radius * .44 * np.sin(t)], 1),
                     (0, 3, 8, 10))
        if ring:
            y, r = ring
            for j in range(8):
                t = np.radians(np.linspace(45*j+4, 45*j+41, 36))
                arc(y, r, t, .20, (20, 255, 217, 41))
                arc(y, r, t, .094, '#27d6bf')
                arc(y, r+.018, t, .032, '#c9fff4')
                arc(y, r*.87, t, .026, '#49d1cd')
        if gem:
            y, r, yaw = gem
            a = math.radians(yaw)
            c, s = math.cos(a), math.sin(a)
            pts = anchor(y) + r * (faces @ [[c, 0, -s], [0, 1, 0], [s, 0, c]])
            for tri in pts:
                normal = np.cross(tri[1]-tri[0], tri[2]-tri[0])
                if normal @ (EYE - tri.mean(0)) <= 0:
                    continue
                n = normal / np.linalg.norm(normal)
                cool, warm = max(0, n @ [-.62, .72, .3]), max(0, n @ [.84, .38, .34])
                color = np.array([28., 61, 82]) + cool*np.array([159, 200, 182])
                color += warm*np.array([241, 121, 15])
                poly(project(tri), tuple(color.clip(0, 255).astype(int)))
        contact = project(anchor(1.20))
        if burst:
            for j in range(8):
                a = math.radians(10 + 45*j)
                vec = np.array([math.cos(a), -math.sin(a)])
                cross = vec[::-1] * [1, -1]
                length = [123, 51, 82, 48][j % 4] * (1.3 - .3*burst)
                for size, color in [(9, (255, 113, 40, int(162*burst))),
                                    (4, (255, 237, 172, int(255*burst)))]:
                    poly([contact + vec*length, contact - cross*size, contact + cross*size], color)
        if sparks:
            for j in range(10):
                a = math.radians(24 + 36*j)
                vec = np.array([math.cos(a), -.65*math.sin(a)])
                delta = [0, -26*sparks]
                tail = contact + sparks * (141 + 18*(j%3)) * vec + delta
                tip = tail + 22*vec
                cross = np.array([math.sin(a), math.cos(a)])
                poly([tail, tip - 5*vec - cross*2, tip, tip - 5*vec + cross*2], '#ffc061')
        x = gap + (i % 3) * (w + gap)
        y = 59 + (i // 3) * (h + gap + 31)
        sheet.paste(tile.resize((w, h), Image.Resampling.LANCZOS), (x, y))
        ink.text((x, y+h+7), f'{f:02}     /     {name}', '#f1bb78' if f == 16 else '#91e3d6',
                 font=label)
    return sheet


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('out', type=Path, help='new directory')
    out = parser.parse_args().out
    out.mkdir(parents=True)
    base, faces = floor(), jewel()
    base.save(out/'plate.png')
    (out/'jewel.glb').write_bytes(glb(faces))
    storyboard(base, faces).save(out/'poses.png')


if __name__ == '__main__':
    main()
