#!/usr/bin/env python3
"""Bundle Strikeframe source and optional prebuilt Linux musl executables locally."""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import posixpath
import re
import struct
import subprocess
import tarfile
import tempfile
import tomllib
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {"aarch64-unknown-linux-musl": 183, "x86_64-unknown-linux-musl": 62}
# Name media and trial records explicitly. Never glob artist or observer directories.
COMMON = """
    LICENSE README.md skills/strikeframe/SKILL.md docs/**/*.md
    tools/benchmark.py tools/benchmark_batch.py tools/fixtures/corona.fx
    tools/blender_composite.py tools/blender_lights.py tools/reel.py
    examples/airlock.fx examples/eclipse.fx examples/frost.fx examples/inferno.fx
    examples/ink.fx examples/rail.fx examples/seal.fx examples/storm.fx examples/strike.fx
    examples/foley.batch examples/studio.batch examples/strike.plan
    examples/*/**/*.fx examples/*/**/*.glb
    showcase/README.md showcase/reel.mp4 showcase/reel.png showcase/duel.mp4
    showcase/airlock.png showcase/airlock.wav showcase/ascension.mp4 showcase/ascension.png
    showcase/batch.png showcase/blender.png showcase/bloom.png showcase/eclipse.mp4
    showcase/eclipse.png showcase/foley.png showcase/foley.wav showcase/frost.mp4
    showcase/inferno.mp4 showcase/inferno.png showcase/ink.mp4 showcase/ink.png
    showcase/layers.png showcase/moonfall.mp4 showcase/moonfall.png showcase/prism.mp4
    showcase/lighting.png showcase/lighting.mp4
    showcase/rail.mp4 showcase/seal.mp4 showcase/storm.mp4 showcase/strike.mp4
    showcase/strike.png showcase/sunwing.mp4 showcase/sunwing.png showcase/tidefan.png
    showcase/first-use/Heavy.fx showcase/first-use/Late.fx showcase/first-use/Moon.fx
    showcase/first-use/Moon.png showcase/first-use/Timing.png
    showcase/game-kit/README.md showcase/game-kit/atlas.png
    showcase/game-kit/manifest.json showcase/game-kit/mix.wav
    showcase/interop/azimuth.glb showcase/interop/geometry.png showcase/interop/interop.mp4
    showcase/interop/lock.fx showcase/interop/vane.glb
    showcase/prism/README.md showcase/prism/prism.fx.in

    benchmarks/duel/README.md benchmarks/duel/REPEAT.md benchmarks/duel/SHA256SUMS
    benchmarks/duel/brief.md benchmarks/duel/methods.md benchmarks/duel/operator.md
    benchmarks/duel/jewel.glb benchmarks/duel/plate.png benchmarks/duel/poses.png
    benchmarks/duel/fx/shot.fx benchmarks/duel/blender/shot.py
    benchmarks/duel/audit.py benchmarks/duel/compare.py benchmarks/duel/fixtures.py
    benchmarks/duel/record.py benchmarks/duel/replay.py benchmarks/duel/test_duel.py
    benchmarks/duel/verify.py

    benchmarks/duel/results/fx/audit.json benchmarks/duel/results/fx/events.jsonl
    benchmarks/duel/results/blender/audit.json benchmarks/duel/results/blender/events.jsonl
    benchmarks/duel/results/interrupted/attempts.jsonl
    benchmarks/duel/results/interrupted/environment.json
    benchmarks/duel/results/memory.csv benchmarks/duel/results/detail.png
    benchmarks/duel/results/attempts.jsonl benchmarks/duel/results/environment.json
    benchmarks/duel/results/timing.json
    benchmarks/duel/results/comparison/frames.csv
    benchmarks/duel/results/comparison/summary.json
    benchmarks/duel/results/comparison/pair-16.png
    benchmarks/duel/results/comparison/pair-23.png
    benchmarks/duel/results/comparison/motion.png

    benchmarks/duel/repeat/attempts.jsonl benchmarks/duel/repeat/environment.json
    benchmarks/duel/repeat/timing.json
    benchmarks/duel/repeat/comparison/frames.csv
    benchmarks/duel/repeat/comparison/summary.json
    benchmarks/duel/repeat/comparison/pair-16.png
    benchmarks/duel/repeat/comparison/pair-23.png
    benchmarks/duel/repeat/comparison/motion.png
"""
EXTRA_INPUTS = """
    examples/**/*.fx.in examples/**/*.plan examples/**/*.batch
    examples/**/*.obj examples/**/README.md
"""
SOURCE = """
    Cargo.toml Cargo.lock build.rs src/**/*.rs tests/**/*.rs
    tests/test_packaging.py tools/packaging.py tools/packaging-musl.txt
    showcase/PROJECT-IDEA.txt
"""
# Reject common home paths and credentials without printing the matching data.
PRIVATE = re.compile(
    rb"/(?:home|Users)/[^/\s]+/|[A-Za-z]:\\Users\\|[.]work/|[.]cargo/registry/"
    rb"|https?://[^\s/:]+:[^\s/@]+@|AKIA[A-Z0-9]{16}"
    rb"|-----BEGIN [A-Z ]*PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9]{30,}"
    rb"|github_pat_[A-Za-z0-9_]{40,}|sk-[A-Za-z0-9_-]{32,}"
)
LINK = re.compile(r'''\]\(([^)\s]+)\)|<(?:a|img)\s+[^>]*?(?:href|src)=["']([^"']+)["']''')


def collect(patterns, *, optional=False):
    files = {}
    for pattern in patterns.split():
        paths = list(ROOT.glob(pattern))
        if not paths and not optional:
            raise ValueError(f"missing release input: {pattern}")
        for path in paths:
            relative = path.relative_to(ROOT)
            if (not path.is_file() or path.resolve() != path
                    or any(part.startswith(".") or part in {"target", "out", "dist", "__pycache__"}
                           for part in relative.parts)):
                raise ValueError(f"unsafe release input: {relative}")
            files[relative.as_posix()] = path.read_bytes()
    return files


def shared_inputs():
    files = collect(COMMON) | collect(EXTRA_INPUTS, optional=True)
    # build.rs embeds every top-level preset, including untracked local drafts.
    for path in (ROOT / "examples").glob("*.fx"):
        if path.relative_to(ROOT).as_posix() not in files:
            raise ValueError(f"unlisted embedded preset: {path.name}")
    return files


def check_links(files):
    for name, data in files.items():
        if not name.endswith(".md"):
            continue
        for md, html in LINK.findall(data.decode()):
            url = urlsplit(md or html)
            if url.scheme in ("http", "https", "mailto") or not url.path:
                continue
            dest = posixpath.normpath(posixpath.join(posixpath.dirname(name), unquote(url.path)))
            if dest not in files and not any(k.startswith(dest + "/") for k in files):
                raise ValueError(f"{name} links to missing release file: {dest}")


def binary(path, target):
    if path.is_symlink() or not path.is_file() or not os.access(path, os.X_OK):
        raise ValueError(f"expected an executable file: {path}")
    data = path.read_bytes()
    if (len(data) < 64 or data[:6] != b"\x7fELF\x02\x01"
            or int.from_bytes(data[18:20], "little") != TARGETS[target]
            or b"Strikeframe" not in data):
        raise ValueError(f"expected a 64-bit {target} fx executable: {path}")
    # Static PIE may have PT_DYNAMIC, but must have no interpreter or DT_NEEDED.
    offset = struct.unpack_from("<Q", data, 32)[0]
    size, count = struct.unpack_from("<HH", data, 54)
    if size != 56 or not count or offset + count * size > len(data):
        raise ValueError(f"invalid ELF program headers: {path}")
    for i in range(count):
        kind, _, start, _, _, length, _, _ = struct.unpack_from("<II6Q", data, offset + i * size)
        if start + length > len(data):
            raise ValueError(f"truncated ELF segment: {path}")
        if kind == 3 or (kind == 2 and any(
            tag == 1 for tag, _ in struct.iter_unpack("<QQ", data[start:start + length])
        )):
            raise ValueError(f"executable needs a dynamic loader or shared library: {path}")
    return data


def notices(target):
    # Use the same toolchain and locked cache as the build. Never fetch crates.
    metadata = subprocess.check_output([
        "cargo", "metadata", "--format-version=1", "--locked", "--offline",
        "--filter-platform", target,
    ], cwd=ROOT)
    licenses = {}
    for package in json.loads(metadata)["packages"]:
        if package["source"] is None:
            continue
        crate = Path(package["manifest_path"]).parent
        label = f'{package["name"]} {package["version"]}'
        texts = sorted(p for p in crate.iterdir() if p.name.upper().startswith(
            ("LICENSE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")
        ))
        if not texts:
            raise ValueError(f"check license files for {label}")
        for path in texts:
            licenses.setdefault(path.read_text(encoding="utf-8").strip(), []).append(
                f"{label} / {path.name}"
            )
    sections = [
        "Strikeframe uses jpeg-encoder. This software is based in part on the work "
        "of the Independent JPEG Group.",
        "Rust dependency notices for " + target + " (including build and test dependencies)",
    ]
    for text, origins in licenses.items():
        sections.append("\n".join(sorted(origins)) + "\n\n" + text)
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], cwd=ROOT, text=True)
    rust = Path(sysroot.strip()) / "share/doc/rust"
    return {
        "licenses/dependencies.txt": ("\n\n".join(sections) + "\n").encode(),
        "licenses/musl.txt": (ROOT / "tools/packaging-musl.txt").read_bytes(),
        "licenses/rust.html": (rust / "COPYRIGHT-library.html").read_bytes(),
        "licenses/Apache-2.0.txt": (rust / "licenses/Apache-2.0.txt").read_bytes(),
        "licenses/LLVM-exception.txt": (rust / "licenses/LLVM-exception.txt").read_bytes(),
    }


def archive(folder, name, files):
    check_links(files)
    path = folder / (name + ".tar.gz")
    with path.open("xb") as dest, gzip.GzipFile("", "wb", 6, dest, mtime=0) as zipped:
        with tarfile.open(fileobj=zipped, mode="w", format=tarfile.USTAR_FORMAT) as tar:
            for key, data in sorted(files.items()):
                if not data or PRIVATE.search(data) or os.fsencode(ROOT) + b"/" in data:
                    raise ValueError(f"empty input, local path or possible credential in {key}")
                entry = tarfile.TarInfo(f"{name}/{key}")
                script = key.endswith(".py") and os.access(ROOT / key, os.X_OK)
                entry.mode = 0o755 if key == "fx" or script else 0o644
                entry.size = len(data)
                tar.addfile(entry, io.BytesIO(data))
    return f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "dist",
                        help="new or empty output directory (default: dist)")
    parser.add_argument("--binary", action="append", default=[], nargs=2, metavar=("TARGET", "FX"),
                        help="also bundle a prebuilt executable for " + " or ".join(TARGETS))
    args = parser.parse_args()
    if args.out.is_symlink() or (args.out.exists() and any(args.out.iterdir())):
        parser.error("choose a new or empty output directory")
    if len(dict(args.binary)) != len(args.binary) or any(t not in TARGETS for t, _ in args.binary):
        parser.error("specify each supported target at most once")
    manifest = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    workspace = manifest["workspace"]
    version = workspace["package"]["version"]
    if not re.fullmatch(r"[0-9][0-9A-Za-z.+-]*", version):
        parser.error("unexpected workspace version")
    stem = "strikeframe-" + version
    common = shared_inputs()
    source = collect(SOURCE)
    for crate in workspace["members"]:
        if not re.fullmatch("crates/[a-z0-9_-]+", crate):
            parser.error(f"unexpected workspace member: {crate}")
        common.update(collect(f"{crate}/README.md"))
        source.update(collect(f"{crate}/Cargo.toml {crate}/src/**/*.rs"))
        for tree in ("tests", "examples"):
            if (ROOT / crate / tree).is_dir():
                source.update(collect(f"{crate}/{tree}/**/*.rs"))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.out.parent) as tmp:
        folder = Path(tmp) / "release"
        folder.mkdir()
        sums = archive(folder, stem + "-source", common | source)
        for target, path in sorted(args.binary):
            fx = binary(Path(path), target)
            sums += archive(folder, stem + "-" + target, common | notices(target) | {"fx": fx})
        (folder / "SHA256SUMS").write_text(sums, encoding="ascii")
        folder.rename(args.out)
    print(sums, end="")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, struct.error, subprocess.CalledProcessError) as error:
        raise SystemExit(f"packaging failed: {error}") from None
