"""Build the Strikeframe reel from native 60 fps sequences and PCM mixes."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

EXAMPLES = Path(__file__).resolve().parents[1] / "examples"
# Scene, first frame, exclusive end, temporal samples, shutter fraction.
SHOTS = [
    ("strike", 16, 82, 3, ".55"),
    ("storm", 8, 137, 3, ".55"),
    ("mesh/tidefan", 6, 110, 3, ".55"),
    ("ink", 7, 164, 3, ".55"),
    ("moonfall/moonfall", 6, 222, 7, ".31"),
]


def encode(ffmpeg, sources, destination):
    # Cut both streams on the same boundary. 48 kHz / 60 fps = 800 sample frames.
    inputs, filters = [], []
    for i, folder in enumerate(sources):
        _, start, end, _, _ = SHOTS[i]
        inputs += [
            "-threads", "1", "-framerate", "60", "-i", folder / "%05d.png",
            "-i", folder / "mix.wav",
        ]
        filters += [
            f"[{2*i}:v]trim=start_frame={start}:end_frame={end},setpts=PTS-STARTPTS[v{i}]",
            f"[{2*i+1}:a]atrim=start_sample={800*start}:end_sample={800*end},asetpts=PTS-STARTPTS[a{i}]",
        ]
    cuts = "".join(f"[v{i}][a{i}]" for i in range(len(SHOTS)))
    filters += [
        f"{cuts}concat=n={len(SHOTS)}:v=1:a=1[raw][audio]",
        "[raw]scale=out_color_matrix=bt709,format=yuv420p,"
        "setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709[video]",
    ]
    subprocess.run([
        ffmpeg, "-nostdin", "-loglevel", "error", "-n", *inputs,
        "-filter_complex_threads", "2", "-filter_complex", ";".join(filters),
        "-map", "[video]", "-map", "[audio]", "-r", "60",
        "-c:v", "libx264", "-threads", "3", "-preset", "slow", "-crf", "14",
        "-c:a", "aac", "-b:a", "256k", "-movflags", "+faststart", destination,
    ], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fx", default="fx", help="Strikeframe executable")
    parser.add_argument("-o", "--out", type=Path, required=True, help="new output directory")
    args = parser.parse_args()
    ffmpeg = os.environ.get("FX_FFMPEG") or "ffmpeg"
    for program in (args.fx, ffmpeg):
        if not shutil.which(program):
            parser.error(f"executable not found: {program}")
    if args.out.exists():
        parser.error("choose a new output directory")
    with tempfile.TemporaryDirectory() as tmp:
        sources = []
        for scene, _, _, samples, shutter in SHOTS:
            folder = Path(tmp) / Path(scene).stem
            subprocess.run([
                args.fx, "sequence", EXAMPLES / (scene + ".fx"),
                "--set", "scene.fps=60", "--size", "1200x800", "--samples", str(samples),
                "--shutter", shutter, "--wav", "-o", folder,
            ], check=True)
            sources.append(folder)
        movie = Path(tmp) / "reel.mp4"
        encode(ffmpeg, sources, movie)
        args.out.mkdir(parents=True)
        shutil.copyfile(movie, args.out / movie.name)
        shutil.copyfile(sources[-1] / "00105.png", args.out / "reel.png")


if __name__ == "__main__":
    main()
