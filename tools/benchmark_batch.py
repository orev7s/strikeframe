#!/usr/bin/env python3
"""Benchmark the release CLI from a fresh directory. Python 3.9+, Linux."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shlex
import statistics
import subprocess
import tempfile
import time

# The input files are made before timing. No downloads or external codecs.
MESH = """v 0 1.6 0
v -.7 .2 0
v 0 .1 .55
v .7 .2 0
v 0 .1 -.55
v 0 -1 0
f 1 2 3
f 1 3 4
f 1 4 5
f 1 5 2
f 6 3 2
f 6 4 3
f 6 5 4
f 6 2 5
"""
PRISM = """scene "Quartz lock" dur=2s seed=612
mark hit 660ms
point lock -.55,2.6,-.2
mesh jewel path="media/blue gem.obj" at=145ms dur=1.2s pos=lock radius=~.05,1.19,1.55,1.37,.01 angle=0,174 pitch=18,33 roll=-17,14 color=198aaa accent=8cffff rim=2 count=75 speed=1.6
ring band at=210ms dur=1s pos=lock radius=~1.8,1.4,.1 plane=ground color=ff982c accent=fff5d0 width=.04
wave pulse at=hit pos=foot dur=570ms radius=2.3 width=.05 color=18bfef
sfx clack sample path="media/latch hit.wav" at=hit dur=380ms gain_db=-3
sfx ring glass at=hit dur=915ms gain_db=-10 pitch=4
"""
MIXED = """shot vault @airlock
shot quartz "asset kit/blue lock.fx" at=hit+4f
shot kiln at=hit+15f
scene "Crosswind" dur=2s seed=39
mark hit 480ms
fire left pos=foot at=205ms dur=1.12s grid=96 wind=-.6 turbulence=2 radius=1.8
fire right pos=foot at=315ms dur=1.22s grid=112 wind=.65 turbulence=1.7 radius=1.82
smoke soot pos=foot at=hit dur=1.41s grid=96 wind=.4 turbulence=1 radius=2.6
sparks ash pos=foot at=hit dur=965ms count=52 color=ff9146 speed=7
sfx fuel fire at=225ms dur=1.3s gain_db=-6
sfx vent impact at=hit dur=650ms pitch=-9 gain_db=-5

pass review
  inspect -a hit-6f,hit,hit+12f --size 288x192
"""


def inputs(fx):
    example = subprocess.check_output([fx, 'batch', 'example']).decode()
    Path('example.batch').write_text(example)
    media = Path('asset kit/media')
    media.mkdir(parents=True)
    (media / 'blue gem.obj').write_text(MESH)
    (media.parent / 'blue lock.fx').write_text(PRISM)
    subprocess.run([fx, 'audio', '-', '-o', media / 'latch hit.wav'], check=True,
                   stdout=subprocess.DEVNULL, input=b'scene Latch dur=400ms\nmark hit 0\nsfx lock metal at=hit dur=350ms pitch=-3\n')
    Path('mixed.batch').write_text(example.split('shot fault ')[0] + MIXED)


def standalone(fx, case, manifest):
    """Prepare matching independent inputs for these two known manifests."""
    body, passes = manifest.read_text().split('\npass ', 1)
    shots = {}
    for block in re.split('^shot ', body, flags=re.M)[1:]:
        header, _, inline = block.partition('\n')
        name, *args = shlex.split(header)
        at = next((a[3:] for a in args if a.startswith('at=')), 'hit')
        source = Path(name + '.fx')
        if args[0].startswith('@'):
            source.write_bytes(subprocess.check_output([fx, 'new', args[0][1:]]))
            edits = [a for a in args[1:] if not a.startswith('at=')]
            if edits:
                subprocess.check_output([fx, 'patch', source, '--in-place', *edits])
        elif args[0].endswith('.fx'):
            source = Path(args[0])
        else:
            source.write_text(inline)
        if case == 'full':
            plan = Path(name + '.plan')
            plan.write_text(f'input {source}\npass ' + passes.replace('{at}', at))
            shots[name] = ['run', str(plan)]
        else:
            cmd, *options = shlex.split(passes.splitlines()[1].replace('{at}', at))
            shots[name] = [cmd, str(source), *options]
    if len(shots) != 12:
        raise ValueError('The example changed, expected twelve shots')
    return shots


def measure(commands, warmup=False):
    replies, cpu, rss, threads = [], 0, 0, 0
    start = time.perf_counter()
    for cmd in commands:
        with subprocess.Popen(cmd, stdout=subprocess.PIPE) as p:
            if warmup:
                # Keep monitoring outside the timed trials.
                while p.poll() is None:
                    try:
                        status = Path(f'/proc/{p.pid}/status').read_text()
                        threads = max(threads, int(status.split('Threads:')[1].split()[0]))
                    except FileNotFoundError:
                        break
                    time.sleep(.002)
                data = p.stdout.read()
            else:
                data = p.stdout.read()
                _, status, usage = os.wait4(p.pid, 0)
                p.returncode = os.waitstatus_to_exitcode(status)
                cpu += usage.ru_utime + usage.ru_stime
                rss = max(rss, usage.ru_maxrss)
            if p.returncode:
                raise subprocess.CalledProcessError(p.returncode, cmd)
            replies.append(data)
    return dict(wall_s=time.perf_counter() - start, cpu_s=cpu, rss_kib=rss,
                stdout_bytes=sum(map(len, replies)), commands=commands,
                stdout=b''.join(replies).decode()), threads


def products(case, out, names, batch):
    """Compare every deliverable, including WAVs, timing reports and reverse views."""
    files = {}
    for name in names:
        root = out / 'shots' / name if batch else out / name
        if case != 'mixed':
            files[name + '/proof'] = (root / '001-proof/001-frame/frame.png'
                                      if batch or case == 'full' else root.with_suffix('.png'))
        if case == 'full':
            files[name + '/hero'] = root / '002-finish/002-frame/hero.png'
            review = root / '002-finish/001-inspect/review'
        elif case == 'mixed':
            review = root / '001-review/001-inspect/review' if batch else root
        else:
            continue
        for file in ('report.json', 'mix.wav', 'sheet.png', 'sound.png'):
            if not (review / file).is_file():
                raise FileNotFoundError(review / file)
        for path in review.iterdir():
            files[name + '/' + path.name] = path
    return {name: hashlib.sha256(path.read_bytes()).hexdigest() for name, path in files.items()}


def benchmark(fx, case, rounds):
    manifest = Path('mixed.batch' if case == 'mixed' else 'example.batch')
    shots = standalone(fx, case, manifest)
    modes = ['one', 'default', 'twelve', 'separate']
    trials = {m: [] for m in modes}
    threads, boards, reference = {}, {}, None
    for i in range(rounds + 1):  # First round warms each mode. Rotate the rest.
        for mode in modes:
            with tempfile.TemporaryDirectory(dir='.') as tmp:
                out = Path(tmp).resolve().relative_to(Path.cwd())
                if mode == 'separate':
                    commands = [[fx, *cmd, '-o', str(out / (n + ('.png' if case == 'proof' else '')))]
                                for n, cmd in shots.items()]
                else:
                    out /= 'batch'
                    cap = {'one': ['--jobs', '1'], 'default': [], 'twelve': ['--jobs', '12']}[mode]
                    commands = [[fx, 'batch', 'run', str(manifest), '-o', str(out), *cap]]
                    if case == 'proof':
                        commands[0].append('--manual')
                result, observed = measure(commands, warmup=i == 0)
                if mode != 'separate':
                    passes = [json.loads(s) for s in result['stdout'].splitlines()]
                    for summary in passes:
                        report = json.loads(Path(summary['report']).read_text())
                        if summary['completed'] != 12 or [s['name'] for s in report['shots']] != list(shots):
                            raise ValueError('Missing or reordered shots')
                        board = hashlib.sha256(Path(summary['preview']).read_bytes()).hexdigest()
                        if boards.setdefault(summary['pass'], board) != board:
                            raise ValueError('Board changed between runs')
                    result['peaks'] = [p['peak'] for p in passes]
                hashes = products(case, out, shots, mode != 'separate')
                if reference is None:
                    reference = hashes
                elif reference != hashes:
                    raise ValueError('Different products', sorted(k for k in reference.keys() | hashes.keys()
                                                                 if reference.get(k) != hashes.get(k)))
                result['disk_bytes'] = sum(p.stat().st_size for p in out.rglob('*') if p.is_file())
                if i:
                    trials[mode].append(result)
                else:
                    threads[mode] = observed
        modes = modes[1:] + modes[:1]
    keys = ('wall_s', 'cpu_s', 'rss_kib', 'stdout_bytes', 'disk_bytes')
    medians = {m: {k: statistics.median(t[k] for t in rows) for k in keys} for m, rows in trials.items()}
    return dict(medians=medians, warmup_max_threads=threads, trials=trials,
                equal_files=len(reference), board_sha256=boards)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('fx', type=Path, help='Path to a release executable')
    parser.add_argument('--rounds', type=int, default=4, help='Measured rounds after warmup')
    parser.add_argument('--full', action='store_true', help='Also time both passes of the example')
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error('rounds must be positive')
    fx = str(args.fx.resolve(strict=True))
    cwd = Path.cwd()
    with tempfile.TemporaryDirectory(prefix='fx-') as tmp:
        try:
            os.chdir(tmp)
            inputs(fx)
            report = dict(binary_sha256=hashlib.sha256(Path(fx).read_bytes()).hexdigest(),
                          cpus=sorted(os.sched_getaffinity(0)), machine=platform.machine(),
                          cwd=str(Path.cwd()), load_start=os.getloadavg(), rounds=args.rounds)
            report['startup'] = [measure([[fx, '--version']])[0] for _ in range(12)]
            for case in ['proof', 'mixed'] + (['full'] if args.full else []):
                report[case] = benchmark(fx, case, args.rounds)
            report['load_end'] = os.getloadavg()
            print(json.dumps(report, indent=2))
        finally:
            os.chdir(cwd)


if __name__ == '__main__':
    main()
