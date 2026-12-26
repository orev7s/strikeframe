"""Compare two native Lantern sequences according to methods.md and make review copies."""
import argparse
import csv
import hashlib
import json
import math
from pathlib import Path
from statistics import fmean

import numpy as np
from PIL import Image, ImageDraw, ImageFont

from record import HERE, SOURCES, require

THRESHOLDS = (12, 48)
NAMES = [f'{i:05}.png' for i in range(48)]
REST = (*range(6), *range(43, 48))
SIZE = (720, 480)


def check_names(folder):
    files = {p.name for p in folder.iterdir()}
    allowed = set(NAMES) | {'manifest.json'}
    require(set(NAMES) <= files <= allowed, f'missing or extra files in {folder.name}')
    require(all(p.is_file() and not p.is_symlink() for p in folder.iterdir()), 'expected files')
    if 'manifest.json' in files:
        m = json.loads((folder/'manifest.json').read_bytes())
        require(m['frame_count'] == 48 and m['fps'] == 24 and m['size'] == list(SIZE)
                and m['duration_s'] == 2, 'wrong manifest timing or size')
        require('audio' not in m and all(e['type'] != 'sound' for e in m['events']), 'audio cue')
        require([f['file'] for f in m['frames']] == NAMES, 'wrong manifest sequence')
        for i, frame in enumerate(m['frames']):
            require(frame['index'] == i and math.isclose(frame['time_s'], i/24)
                    and math.isclose(frame['duration_s'], 1/24), f'bad timestamp at {i}')


def decode(path):
    with path.open('rb') as stream:
        header = stream.read(26)
    require(len(header) == 26 and header[24:26] in (b'\x08\x02', b'\x08\x06'),
            f'{path.name} needs 8-bit RGB or RGBA')
    with Image.open(path) as im:
        require(im.format == 'PNG' and im.size == SIZE, f'invalid PNG {path.name}')
        im.verify()
    with Image.open(path) as im:
        require(im.n_frames == 1 and 'transparency' not in im.info, 'expected one opaque image')
        if 'A' in im.mode:
            require(im.getextrema()[3] == (255, 255), f'partial alpha in {path.name}')
        return im.convert('RGB')


def sequence_id(folder):
    check_names(folder)
    h = hashlib.sha256()
    for name in NAMES:
        h.update(decode(folder/name).tobytes())
    return h.hexdigest()


def geometry(mask, active):
    y, x = np.nonzero(mask)
    if not len(x):
        return dict(area=0, energy=0, cx=None, cy=None, left=None, top=None, right=None, bottom=None)
    return dict(area=len(x), energy=int(active[mask].sum()),
                cx=float(x.mean()+.5), cy=float(y.mean()+.5), left=int(x.min()), top=int(y.min()),
                right=int(x.max()+1), bottom=int(y.max()+1))


def measure(frame, plate, left, right):
    p, a, b = [np.asarray(im, dtype=np.int16) for im in (plate, left, right)]
    error = np.abs(a-b)
    activity = [np.abs(im-p).max(axis=2) for im in (a, b)]
    row = dict(frame=frame, seconds=frame/24, full_mae=float(error.mean()))
    for tool, delta in zip(SOURCES, activity):
        row[tool+'_max_delta'] = int(delta.max())
        row[tool+'_pixels_over_one'] = int(np.count_nonzero(delta > 1))
    for threshold in THRESHOLDS:
        prefix = f't{threshold}_'
        ma, mb = masks = [d >= threshold for d in activity]
        union = ma | mb
        area = int(np.count_nonzero(union))
        ga, gb = [geometry(mask, d) for mask, d in zip(masks, activity)]
        for tool, g in zip(SOURCES, (ga, gb)):
            row.update({prefix+tool+'_'+k: v for k, v in g.items()})
        pair = dict(union=area, iou=None, union_mae=None, center_px=None, width_px=None, height_px=None)
        if area:
            pair.update(iou=int(np.count_nonzero(ma & mb))/area,
                        union_mae=float(error[union].mean()))
        if ga['area'] and gb['area']:
            pair.update(center_px=math.hypot(ga['cx']-gb['cx'], ga['cy']-gb['cy']),
                        width_px=abs((ga['right']-ga['left'])-(gb['right']-gb['left'])),
                        height_px=abs((ga['bottom']-ga['top'])-(gb['bottom']-gb['top'])))
        row.update({prefix+k: v for k, v in pair.items()})
    return row


def timing(rows, key):
    active = [r for r in rows if r[key+'area']]
    if not active:
        return dict(first=None, last=None, peak_area=None, peak_energy=None)
    return dict(first=active[0]['frame'], last=active[-1]['frame'],
                peak_area=max(active, key=lambda r: r[key+'area'])['frame'],
                peak_energy=max(active, key=lambda r: r[key+'energy'])['frame'])


def summarize(rows):
    rest = [r for r in rows if r['frame'] in REST]
    overview = dict(full_mae=fmean(r['full_mae'] for r in rows), rest={})
    for tool in SOURCES:
        overview['rest'][tool] = dict(max_delta=max(r[tool+'_max_delta'] for r in rest),
                                      violations={r['frame']: r[tool+'_pixels_over_one'] for r in rest
                                                  if r[tool+'_pixels_over_one']})
    for t in THRESHOLDS:
        prefix = f't{t}_'
        result = {}
        for name in ('union_mae', 'iou', 'center_px', 'width_px', 'height_px'):
            vals = [r[prefix+name] for r in rows if r[prefix+name] is not None]
            result[name] = dict(mean=fmean(vals) if vals else None, frames=len(vals))
        a, b = [timing(rows, prefix+tool+'_') for tool in SOURCES]
        delta = {k: b[k]-a[k] if b[k] is not None and a[k] is not None else None for k in a}
        result['frames'] = dict(fx=a, blender=b, blender_minus_fx=delta)
        overview[f't{t}'] = result
    return overview


def pair_image(left, right, frame):
    # Full-size, unmodified camera rasters with one external label strip.
    w, h = SIZE
    pair = Image.new('RGB', (w*2, h+40), '#111721')
    drawing = ImageDraw.Draw(pair)
    font = ImageFont.load_default(size=20)
    drawing.line((w, 6, w, 34), fill='#44546b')
    for x, img, tool in [(0, left, 'Strikeframe'), (w, right, 'Blender')]:
        pair.paste(img, (x, 40))
        drawing.text((x+18, 8), tool, fill='#e8eff4', font=font)
        drawing.text((x+w-22, 8), f'Frame {frame:02}', fill='#8fe1d3', font=font, anchor='ra')
    return pair


def compare(fx, blender, out):
    for folder in (fx, blender):
        check_names(folder)
    out.mkdir(parents=True)
    bg = decode(HERE/'plate.png')
    rows, pairs = [], []
    for i, name in enumerate(NAMES):
        left, right = decode(fx/name), decode(blender/name)
        rows.append(measure(i, bg, left, right))
        pairs.append(pair_image(left, right, i))
    summary = summarize(rows)
    with (out/'frames.csv').open('x', encoding='utf-8', newline='') as stream:
        writer = csv.DictWriter(stream, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)
    (out/'summary.json').write_text(json.dumps(summary, indent=2)+'\n', encoding='utf-8')
    for f in (16, 23):
        pairs[f].save(out/f'pair-{f}.png')
    # APNG uses millisecond durations in Pillow. Round endpoints, keeping exactly 2000 ms.
    durations = [round((i+1)*1000/24)-round(i*1000/24) for i in range(48)]
    pairs[0].save(out/'motion.png', save_all=True, append_images=pairs[1:], duration=durations,
                  loop=0, compress_level=4)
    with Image.open(out/'motion.png') as proof:
        require(proof.n_frames == 48, 'lost APNG frames')
        for i, expected in enumerate(pairs):
            proof.seek(i)
            require(proof.tobytes() == expected.tobytes(), f'proof mismatch at {i}')
            require(proof.info['duration'] == durations[i], 'wrong proof timing')
    return summary


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('fx', type=Path)
    parser.add_argument('blender', type=Path)
    parser.add_argument('output', type=Path, help='new directory')
    args = parser.parse_args()
    print(json.dumps(compare(args.fx, args.blender, args.output), indent=2))
