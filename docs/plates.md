# Put effects over footage

Use one `plate` row for a local still or numbered PNGs. The stage stays the default in scenes without a plate. Paths resolve from the scene file. Quote spaces. Omit `bg` or set `bg=plate`.

[Watch Prism break](../showcase/prism.mp4) or [rebuild the moving shield over the rail shot](../showcase/prism/README.md).

## Try a shot from scratch

Run in an empty directory. This makes a moving background with the built-in strike, then adds a second impact. The new mark drives both the flash and the crack.

```sh
fx new strike -o base.fx
fx sequence base.fx --size 450x300 -s scene.fps=30 --wav -o take
cat > shot.fx <<'SHOT'
scene "Second impact" size=450x300 fps=30 dur=48f
plate back path=take frames=48 fps=30
mark hit 15f
flash flare pos=target at=hit color=#46caff radius=1.3 angle=35
shards ice pos=target at=hit dur=670ms color=#458aff accent=#cfffff count=24
sfx bed sample path=take/mix.wav dur=48f gain_db=-5
sfx snap crack at=hit dur=180ms pitch=4 gain_db=-7
SHOT
fx frame shot.fx -a hit -o proof.png
fx sheet shot.fx -a hit-1f,hit,hit+3f,hit+8f -o motion.png
fx render shot.fx -o cut.avi
```

For a still, replace the plate line with `plate back path="clean take.png"`. Remove the bed cue if there's no WAV. PNGs carry no sound. Even a sequence with a manifest needs an explicit `sfx` sample. The sample's `dur` selects how much to play, defaulting to 600 ms.

## Place, animate and retime

To land `pos=target` at pixel (306, 108) on this 450×300 plate, run `fx project target --size 450x300`. Its unplaced `uv` is (.452445, .659220). For each axis set the plate center to `desired_uv - scale × (uv - .5)`. At scale 1, use `fx frame shot.fx -a hit -s back.x=.727555 -s back.y=.200780 -o aimed.png`. Match `--reverse` on both commands if used. To keep placement at its defaults and pick a world point instead, run `fx project .68,.36 --size 450x300 --y 1`.

```sh
fx frame shot.fx -a hit -s back.x=.68 -s back.y=.36 -o moved.png
fx patch shot.fx back.x=~.68,.5,.45 back.scale=.8,1,1.1 -o animated.fx
fx inspect animated.fx -a 0,hit-2f,hit,hit+4f,end -o review
fx frame animated.fx -s hit.at=17f -a hit -o late.png
```

- `x=.5 y=.5 scale=1` leaves the entire VFX canvas at native size. Its center is measured from the top left in fractions of output width and height. X grows right and Y grows down. Values from -2 to 3 allow offscreen movement. Scale is uniform from .05 to 8. Edges clip.
- Values separated by commas span the **whole scene**. Use explicit normalized keys like `x=~0:.42,.3:.5,1:.65` to ease each segment. See `fx spec curves`. Placement moves only the rendered effect. Changing `hit.at` moves the linked cues and layers. The plate and bed in this recipe stay on their own clocks.
- `--reverse` changes the VFX camera. The plate stays as photographed. `--transparent` and `atlas` export the original unplaced effect alone. Frame sampling and shutter apply to the VFX before placement. There is no tracking, depth or relighting of the input.

## Use your own frames

For example, extract two seconds from a local video with FFmpeg. Start with an empty folder and a clip at least two seconds long.

```sh
mkdir plates
ffmpeg -n -i input.mp4 -t 2 -vf fps=30 -start_number 0 plates/%05d.png
```

Set `plate back path=plates frames=60 fps=30` and match the scene size and duration to your desired output. A sequence reads exactly `00000.png` through `00059.png` here. `first=20 frames=10` instead selects `00020.png` through `00029.png`. No manifest, glob or directory scan is involved.

At time *t* in seconds, the file number is `first + min(floor(t × plate_fps), frames - 1)`. The first number defaults to 0. Plate fps defaults to scene fps. Set it explicitly to keep source speed when changing output fps. Different rates repeat or skip frames. Short sequences hold the last picture. A missing numbered file is an error.

## Quality and recovery

- Inputs are still PNGs, up to 4096 pixels per axis, 9 megapixels and 64 MiB each. Use 1–4096 frames, up to 4 GiB total, file numbers 00000–99999 and integer rates 1–240 fps. Convert animated PNGs to separate files first.
- The renderer normalizes to 8-bit RGBA without color management. Each background stretches to fill the output. Match dimensions to preserve the original pixels outside the effect byte for byte. Resizing and placement use premultiplied bilinear filtering, followed by source-over in display space. PNG sequences retain straight alpha. AVI and MP4 flatten onto black.
- A proof seeks just the requested picture. `fx check`, saving an edit, and full plate exports validate every declared PNG. Direct exports check the bytes against the preflight checksum when reading each picture. Keep inputs stable during export. A new proof in a session sees a replaced PNG immediately.
- For a restartable delivery, use [durable passes](passes.md). Initialization validates and copies **all** declared ranges, including planned edits. Overlapping ranges of the same path share copies. The same 4096-file and 4 GiB limits apply across the job. Resume and approval verify the copies independently of the originals. An approval can select only copied paths and numbers. Start a new job for new media.
