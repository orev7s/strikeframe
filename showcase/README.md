# Strikeframe reel

[Play with sound](reel.mp4) · [Open the poster](reel.png) · [Use the opening strike in a game](game-kit/README.md)

A red blade strikes first. Lightning follows it across the stage. Watch the painted sun on the fan reappear in the brushstroke, then listen for the moment the moon reverses course.

## The cut

The stage stays fixed. Each cut falls between effects, after the sound dies away. The linked scenes supply every frame and sound. The reel runs **11.2 seconds at 60 fps**, with 1200×800 video and a 48 kHz stereo mix.

| Editable scene | Source frames | Reel start | Hit in reel | Listen for |
| --- | --- | ---: | ---: | --- |
| [Carmine cut](../examples/strike.fx) | [16, 82) | 0 | 14 | Metal ringing after contact |
| [Forked return](../examples/storm.fx) | [8, 137) | 66 | 100 | A second crack nine frames later |
| [Tide fan](../examples/mesh/tidefan.fx) | [6, 110) | 195 | 243 | The clasp snapping into place |
| [Vermilion tide](../examples/ink.fx) | [7, 164) | 299 | 352 | A low stamp as the red ink blooms |
| [Moonfall](../examples/moonfall/moonfall.fx) | [6, 222) | 456 | 552 | Debris trailing the rebound to the left |

Frames start at zero. Each range includes the first frame and excludes the end. All numbers use the 60 fps render clock, including Tide fan. The mix advances 800 stereo sample frames per video frame. The poster is reel frame 555, three frames after the parry.

## Rebuild

Run from the project root with `fx` on PATH. The [reel helper](../tools/reel.py) uses Python 3 and FFmpeg with libx264 and AAC. Set `FX_FFMPEG` to the encoder executable if it is outside PATH. Keep [tidefan.glb](../examples/mesh/tidefan.glb) and [moon.glb](../examples/moonfall/moon.glb) beside their scenes.

```sh
python3 tools/reel.py -o screening
```

This creates `screening/reel.mp4` and `screening/reel.png`. Use a new directory each time. To use a local executable, add `--fx ./fx`. The helper renders PNG sequences and WAVs, trims them together, and encodes once. It uses three samples at a .55 shutter for the first four scenes. Seven samples at .31 keep the spinning moon legible.

## Change the parry

Try the catch six frames earlier. Open `earlier/compare.png` to see both shots at the same instants. Listen to `earlier/before.wav` and `earlier/after.wav`. The impact moves from 1.70 to 1.60 seconds. The source stays unchanged.

```sh
scene=examples/moonfall/moonfall.fx
fx frame "$scene" --set hit.at=96f -a 96f --size 420x280 \
  --samples 3 --shutter .31 -o catch.png
fx compare "$scene" --set hit.at=96f -a 96f,102f,111f --size 420x280 \
  --samples 3 --shutter .31 -o earlier
```

To render the original full shot and its poster without FFmpeg, run the two commands below. The `moon` directory contains numbered PNGs, the timing manifest and `mix.wav`.

```sh
fx sequence examples/moonfall/moonfall.fx --set scene.fps=60 \
  --size 1200x800 --samples 7 --shutter .31 --wav -o moon
fx frame examples/moonfall/moonfall.fx -a hit+3f \
  --size 1200x800 --samples 7 --shutter .31 -o poster.png
```
