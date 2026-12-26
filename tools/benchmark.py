#!/usr/bin/env python3
"""Exercise release fx through its real CLI and stdin protocol. Python 3.9+, stdlib."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import statistics
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
SCENES = [ROOT / "examples" / name for name in ("strike.fx", "inferno.fx", "frost.fx")]
SCENES.append(ROOT / "tools/fixtures/corona.fx")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(binary, work, env, size):
    results = {}

    def frame(path, at="hit", flags=""):
        return f"frame --size {size} -a {at} -o {path}.png{flags}"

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

    def session(scene, cases):
        start = time.perf_counter_ns()
        with subprocess.Popen([binary, "session", scene], cwd=work, env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
            try:
                for index, (name, *commands) in enumerate(cases):
                    outputs = [c.split(" -o ")[1].split()[0] for c in commands if c.startswith("frame ")]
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

    fresh("fresh", f"frame strike.fx --size {size} -a hit -o f.png", "f.png")
    session("strike.fx", [
        ("first", frame("g")),
        ("repeat", frame("h")),
        ("edit", "set blade.width=.62", frame("i")),
        ("scrub", frame("j", "hit-3f"), frame("k", "hit+2f"), frame("l", "hit+8f")),
        ("alpha", frame("m", flags=" --transparent")),
        ("return", frame("n")),
        ("shutter", frame("o", flags=" --samples 3")),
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
    session("frost.fx", [("frost_first", frame("p")), ("frost_warm", frame("q"))])
    session("inferno.fx", [
        ("plume_first", frame("r", "hit+26f", " --samples 3")),
        ("plume_warm", frame("s", "hit+26f", " --samples 3")),
    ])
    offsets = [27, 27, 28, 29, 28, 27, 29, 34, 35, 39, 40, 39, 38, 39]
    session("corona.fx", [(f"jet_{i}", frame(f"jet{i}", f"hit+{t}f"))
                          for i, t in enumerate(offsets)])
    seen = {}
    for i, t in enumerate(offsets):
        image = hashes(f"jet_{i}")
        if seen.setdefault(t, image) != image:
            raise RuntimeError(f"fluid seek changed hit+{t}f")
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    default = ROOT / "target/release" / ("fx.exe" if os.name == "nt" else "fx")
    parser.add_argument("--fx", type=Path, default=default)
    parser.add_argument("--baseline", type=Path, help="alternate builds and compare output hashes")
    parser.add_argument("--threads", type=int, default=4)
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--size", default="384x256")
    parser.add_argument("--keep", type=Path, help="new directory for all outputs and results.json")
    args = parser.parse_args()
    if args.rounds < 1 or args.threads < 1:
        parser.error("rounds and threads must be positive")
    if not re.fullmatch(r"[0-9]+x[0-9]+", args.size):
        parser.error("expected --size WIDTHxHEIGHT")
    binaries = {"fx": args.fx.resolve(strict=True)}
    if args.baseline:
        binaries["baseline"] = args.baseline.resolve(strict=True)
    env = dict(os.environ, RAYON_NUM_THREADS=str(args.threads))
    versions = {k: subprocess.check_output([v, "--version"], text=True).strip()
                for k, v in binaries.items()}
    report = dict(host=platform.system(), arch=platform.machine(), versions=versions,
                  cpus=os.cpu_count(), rayon=args.threads, size=args.size,
                  binaries={k: digest(v) for k, v in binaries.items()},
                  scenes={s.name: digest(s) for s in SCENES},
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
                    (work / scene.name).write_bytes(scene.read_bytes())
                rows = run(binaries[key], work, env, args.size)
                report["runs"][key].append(rows)
                if args.keep:
                    (root / "results.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
                print(f"Round {i+1} {key} complete", flush=True)

    reference = report["runs"]["fx"][0]
    for key, runs in report["runs"].items():
        for row in runs:
            for case, result in row.items():
                if result["artifacts"] != reference[case]["artifacts"]:
                    raise RuntimeError(f"different artifact hashes for {case} ({key})")

    print("executable  case           median_ms    min_ms    max_ms   cmds    stdout_B        disk_B")
    seeks = [name for name in reference if name.startswith("jet_") and name not in ("jet_0", "jet_1")]
    cases = {name: [name] for name in reference if name not in seeks}
    cases["jet_seeks"] = seeks

    def span(values):
        lo, hi = min(values), max(values)
        return str(lo) if lo == hi else f"{lo}-{hi}"

    for name, group in cases.items():
        for key, runs in report["runs"].items():
            rows = [r[case] for r in runs for case in group]
            ms = [row["ms"] for row in rows]
            disk = span([sum(n for n, _ in row["artifacts"].values()) for row in rows])
            stdout = span([row["stdout_bytes"] for row in rows])
            print(f"{key:10}  {name:12} {statistics.median(ms):10.2f} {min(ms):9.2f}"
                  f" {max(ms):9.2f} {len(rows[0]['commands']):6} {stdout:>11} {disk:>13}")


if __name__ == "__main__":
    main()
