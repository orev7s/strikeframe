#!/usr/bin/env python3
"""Exercise release fx through its real CLI and stdin protocol. Python 3.9+, stdlib."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
SCENES = ("strike.fx", "inferno.fx", "frost.fx")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(binary, work, env, size):
    results = {}
    frame = f"frame --size {size} -a hit -o f.png"

    def record(name, start, commands, replies, out):
        elapsed = (time.perf_counter_ns() - start) / 1e6
        parsed = [json.loads(reply) for reply in replies]
        if any("error" in reply for reply in parsed):
            raise RuntimeError(parsed)
        files = []
        for path in out:
            target = work / path
            if not target.exists():
                raise RuntimeError(f"missing {path}")
            files.extend([target] if target.is_file() else sorted(target.rglob("*")))
        artifacts = {str(p.relative_to(work)): [p.stat().st_size, digest(p)]
                     for p in files if p.is_file()}
        if not artifacts or any(n == 0 for n, _ in artifacts.values()):
            raise RuntimeError(f"missing or empty {out}")
        results[name] = dict(ms=round(elapsed, 3), commands=commands,
                             stdout_bytes=sum(map(len, replies)),
                             responses=parsed, artifacts=artifacts)

    def fresh(name, command, out):
        start = time.perf_counter_ns()
        proc = subprocess.run([binary, *command.split()], cwd=work, env=env,
                              stdout=subprocess.PIPE, check=True)
        record(name, start, [command], [proc.stdout], [out])

    letters = iter("ghijklmnopqrstuvwxyz")

    def session(scene, cases):
        start = time.perf_counter_ns()
        with subprocess.Popen([binary, "session", scene], cwd=work, env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
            try:
                for index, (name, *commands) in enumerate(cases):
                    outputs = [next(letters) + ".png" for c in commands if c.startswith("frame ")]
                    paths = iter(outputs)
                    commands = [c.replace("f.png", next(paths)) if c.startswith("frame ") else c
                                for c in commands]
                    replies = []
                    if index:
                        start = time.perf_counter_ns()
                    for command in commands:
                        proc.stdin.write((command + "\n").encode())
                        proc.stdin.flush()
                        replies.append(proc.stdout.readline())
                    record(name, start, commands, replies, outputs)
                    results[name]["session"] = scene
            finally:
                proc.stdin.close()
            if proc.wait() != 0:
                raise RuntimeError(f"session failed for {scene}")

    fresh("fresh", frame.replace("frame ", "frame strike.fx "), "f.png")
    session("strike.fx", [
        ("first", frame),
        ("repeat", frame),
        ("edit", "set blade.width=.62", frame),
        ("scrub", *(frame.replace("hit", t) for t in ("hit-3f", "hit+2f", "hit+8f"))),
        ("alpha", frame + " --transparent"),
        ("return", frame),
        ("shutter", frame + " --samples 3"),
    ])
    def hashes(name):
        return list(results[name]["artifacts"].values())

    if hashes("edit") == hashes("first"):
        raise RuntimeError("width edit had no effect")
    for a, b in [("fresh", "first"), ("first", "repeat"), ("edit", "return")]:
        if hashes(a) != hashes(b):
            raise RuntimeError(f"{a} and {b} differ")
    fresh("review", f"inspect strike.fx --size {size} -a 0,hit-2f,hit,hit+3f,end -o review", "review")
    fresh("audio", "audio strike.fx -o mix.wav", "mix.wav")
    fresh("movie", f"render strike.fx --size {size} -o cut.avi", "cut.avi")
    session("frost.fx", [("frost_first", frame), ("frost_warm", frame)])
    plume = frame.replace("hit", "hit+26f") + " --samples 3"
    session("inferno.fx", [("plume_first", plume), ("plume_warm", plume)])
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fx", type=Path, default=ROOT / "target/release/fx")
    parser.add_argument("--baseline", type=Path, help="alternate builds and compare output hashes")
    parser.add_argument("--threads", type=int, default=4)
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--size", default="384x256")
    parser.add_argument("--keep", type=Path, help="new directory for all outputs and results.json")
    args = parser.parse_args()
    if args.rounds < 1 or args.threads < 1:
        parser.error("rounds and threads must be positive")
    binaries = {"fx": args.fx.resolve(strict=True)}
    if args.baseline:
        binaries["baseline"] = args.baseline.resolve(strict=True)
    env = dict(os.environ, RAYON_NUM_THREADS=str(args.threads))
    report = dict(host=platform.system(), arch=platform.machine(),
                  cpus=os.cpu_count(), rayon=args.threads, size=args.size,
                  binaries={k: digest(v) for k, v in binaries.items()},
                  scenes={s: digest(ROOT / "examples" / s) for s in SCENES},
                  runs={k: [] for k in binaries})
    if args.keep:
        args.keep.mkdir(parents=True)
    print(json.dumps({k: v for k, v in report.items() if k != "runs"}), flush=True)
    with tempfile.TemporaryDirectory() as temp:
        root = args.keep or Path(temp)
        for i in range(args.rounds):
            for key in list(binaries)[::1 if i % 2 else -1]:
                work = root / f"{key}-{i}"
                work.mkdir()
                for scene in SCENES:
                    (work / scene).write_bytes((ROOT / "examples" / scene).read_bytes())
                rows = run(binaries[key], work, env, args.size)
                report["runs"][key].append(rows)
                if args.keep:
                    (root / "results.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
                print(f"Round {i+1} {key} complete", flush=True)

    print("executable  case           median_ms    min_ms    max_ms   cmds  stdout_B   disk_B")
    for name, reference in report["runs"]["fx"][0].items():
        for key, runs in report["runs"].items():
            rows = [r[name] for r in runs]
            if any(row["artifacts"] != reference["artifacts"] for row in rows):
                raise RuntimeError(f"different artifact hashes for {name} ({key})")
            ms = [row["ms"] for row in rows]
            row = rows[0]
            disk = sum(n for n, _ in row["artifacts"].values())
            print(f"{key:10}  {name:12} {statistics.median(ms):10.2f} {min(ms):9.2f}"
                  f" {max(ms):9.2f} {len(row['commands']):6} {row['stdout_bytes']:9} {disk:8}")


if __name__ == "__main__":
    main()
