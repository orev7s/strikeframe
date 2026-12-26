"""Time two trusted Lantern sources in serial, then compare the first measured pair."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import resource
import shutil
from statistics import median
import subprocess
import time

from compare import compare, sequence_id
from record import HERE, SOURCES, actual, digest, fixture_ids, portable, render_args, require

THREADS = dict(RAYON_NUM_THREADS='4', OMP_NUM_THREADS='4', OPENBLAS_NUM_THREADS='1')


def schedule():
    for n in range(5):
        for tool in (list(SOURCES) if n % 2 == 0 else list(reversed(SOURCES))):
            yield n, tool


def fingerprint():
    ids = fixture_ids()
    for tool, name in SOURCES.items():
        ids[f'{tool}/{name}'] = digest((HERE/tool/name).read_bytes())
    return ids


def binary_hash(executable):
    path = shutil.which(executable)
    require(path, 'missing executable')
    with open(path, 'rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def cpu_time():
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    return usage.ru_utime + usage.ru_stime


def trial(out, n, tool):
    tag = f'round-{n}/{tool}'
    folder = out/tag
    folder.parent.mkdir(exist_ok=True)
    dest = os.path.relpath(folder, HERE/tool)
    argv, = render_args(tool, dest, [])
    cmd = actual(argv)
    env = {**os.environ, **THREADS}
    console = out/f'round-{n}/{tool}.log'
    with console.open('xb') as log:
        when = datetime.now(timezone.utc).isoformat(timespec='microseconds')
        cpu = cpu_time()
        begin = time.monotonic_ns()
        process = subprocess.run(cmd, cwd=HERE/tool, env=env, stdin=subprocess.DEVNULL,
                                 stdout=log, stderr=subprocess.STDOUT)
        wall = (time.monotonic_ns() - begin) / 1e9
        cpu = cpu_time() - cpu
    row = dict(tool=tool, round=n, warmup=n == 0, cwd=f'benchmarks/duel/{tool}',
               command=[arg if arg != dest else '$OUT/'+tag for arg in argv],
               start_utc=when, wall_s=wall, cpu_s=cpu, status=process.returncode)
    with (out/'attempts.jsonl').open('a', encoding='utf-8') as f:
        f.write(json.dumps(row)+'\n')
    require(not process.returncode, f'{tag} failed, see recorded attempt and log')
    return row


def distribution(values):
    return dict(median=median(values), minimum=min(values), maximum=max(values))


def replay(out):
    # A separate invocation of this program starts with a fresh output directory.
    available = sorted(os.sched_getaffinity(0))
    require(len(available) >= 4, 'need four logical CPUs on Linux')
    cpus = available[:4]
    os.sched_setaffinity(0, cpus)
    inputs = fingerprint()
    out.mkdir(parents=True)
    runtime = dict(machine=platform.machine(), system=platform.system(), cpus=cpus,
                   threads=THREADS, input_sha256=inputs,
                   fx_sha256=binary_hash(os.environ.get('DUEL_FX', 'fx')))
    launcher = os.environ.get('DUEL_BLENDER_LAUNCHER')
    if launcher:
        runtime['blender_launcher_sha256'] = digest(Path(launcher).read_bytes())
        if os.environ.get('DUEL_BLENDER_BINARY'):
            runtime['blender_sha256'] = binary_hash(os.environ['DUEL_BLENDER_BINARY'])
    else:
        runtime['blender_sha256'] = binary_hash('blender')
    (out/'environment.json').write_text(json.dumps(runtime, indent=2)+'\n', encoding='utf-8')
    # Keep pixel reads, digest checks and any substantive console work outside the run series.
    rows = [trial(out, n, tool) for n, tool in schedule()]
    require(inputs == fingerprint(), 'inputs changed during measurement')
    for e in rows:
        folder = out/f"round-{e['round']}"/e['tool']
        e['rgb_sha256'] = sequence_id(folder)
        e['png_bytes'] = sum(p.stat().st_size for p in folder.glob('*.png'))
        log = folder.with_suffix('.log')
        clean = portable(log.read_bytes().decode('utf-8', 'replace'))
        log.write_bytes(clean.encode())
    results = dict(attempts=rows)
    for tool in SOURCES:
        measured = [e for e in rows if e['tool'] == tool and not e['warmup']]
        results[tool] = dict(wall_s=distribution([e['wall_s'] for e in measured]),
                             cpu_s=distribution([e['cpu_s'] for e in measured]),
                             all_rgb_equal=len({e['rgb_sha256'] for e in rows if e['tool'] == tool}) == 1)
    (out/'timing.json').write_text(json.dumps(results, indent=2)+'\n', encoding='utf-8')
    compare(out/'round-1/fx', out/'round-1/blender', out/'comparison')
    return {tool: results[tool] for tool in SOURCES}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path, help='new directory for all attempts and proof')
    print(json.dumps(replay(parser.parse_args().output.resolve()), indent=2))
