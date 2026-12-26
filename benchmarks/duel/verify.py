"""Check the observer's timing table, source identities and lossless proof without rendering."""
import argparse
import csv
from datetime import datetime
import hashlib
import json
import math
from pathlib import Path

from PIL import Image

from compare import decode, measure, summarize
from record import HERE, SOURCES, render_args, require
from replay import distribution, fingerprint, schedule


def read(path):
    return json.loads(path.read_bytes())


def equivalent(a, b):
    if isinstance(a, (float, int)) and isinstance(b, (float, int)):
        return math.isclose(a, b, rel_tol=1e-12, abs_tol=1e-12)
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(equivalent(a[k], b[k]) for k in a)
    return a == b


def verify_timing(root):
    env = read(root/'environment.json')
    require(env['input_sha256'] == fingerprint(), 'different shared inputs or source')
    require(len(set(env['cpus'])) == 4, 'incorrect CPU count')
    timing = read(root/'timing.json')
    raw = [json.loads(s) for s in (root/'attempts.jsonl').read_bytes().splitlines()]
    rows = timing['attempts']
    starts = []
    for (n, tool), event, row in zip(schedule(), raw, rows, strict=True):
        require(all(row[k] == v for k, v in event.items()), 'attempt table differs from log')
        require(row['tool'] == tool and row['round'] == n and row['warmup'] == (n == 0),
                'round order changed')
        require(row['status'] == 0 and row['wall_s'] > 0 and row['cpu_s'] > 0, 'invalid timing')
        cmd, = render_args(tool, f'$OUT/round-{n}/{tool}', [])
        require(row['command'] == cmd and row['cwd'] == f'benchmarks/duel/{tool}', 'invocation differs')
        starts.append(datetime.fromisoformat(row['start_utc']))
    require(starts == sorted(starts), 'attempt timestamps out of order')
    selected = {}
    for tool in SOURCES:
        all_rows = [e for e in rows if e['tool'] == tool]
        selected[tool] = all_rows[1]['rgb_sha256']
        same = len({e['rgb_sha256'] for e in all_rows}) == 1
        require(same == timing[tool]['all_rgb_equal'], 'incorrect repeatability flag')
        for key in ('wall_s', 'cpu_s'):
            require(equivalent(timing[tool][key], distribution([e[key] for e in all_rows[1:]])),
                    f'incorrect {tool} {key} aggregation')
    return selected


def verify_proof(folder, selected):
    hashes = {tool: hashlib.sha256() for tool in SOURCES}
    plate = decode(HERE/'plate.png')
    rows = []
    with Image.open(folder/'motion.png') as im:
        require(im.size == (1440, 520) and im.mode == 'RGB' and im.n_frames == 48, 'wrong proof format')
        for i in range(48):
            im.seek(i)
            ms = round((i+1)*1000/24)-round(i*1000/24)
            require(im.info['duration'] == ms, f'wrong duration at {i}')
            if i in (16, 23):
                with Image.open(folder/f'pair-{i}.png') as still:
                    require(still.size == im.size and still.tobytes() == im.tobytes(),
                            f'mismatched pair at {i}')
            images = [im.crop((x, 40, x+720, 520)) for x in (0, 720)]
            for h, image in zip(hashes.values(), images):
                h.update(image.tobytes())
            rows.append(measure(i, plate, *images))
    require(selected == {tool: h.hexdigest() for tool, h in hashes.items()}, 'motion hash mismatch')
    computed = json.loads(json.dumps(summarize(rows)))
    require(equivalent(computed, read(folder/'summary.json')), 'summary mismatch')
    with (folder/'frames.csv').open(encoding='utf-8', newline='') as table:
        for r, actual in zip(rows, csv.DictReader(table), strict=True):
            require(r.keys() == actual.keys(), 'different metric columns')
            for k, v in r.items():
                got = float(actual[k]) if actual[k] else None
                require(equivalent(v, got), f"metric differs at frame {r['frame']} in {k}")


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('observer', type=Path)
    root = parser.parse_args().observer
    verify_proof(root/'comparison', verify_timing(root))
    print('Verified recorded inputs, schedule, timing calculations and all 48 paired frames.')
