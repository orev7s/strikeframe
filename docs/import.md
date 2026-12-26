# Import a local shot

`fx import` builds an editable [plate](plates.md) and [sound](sound.md) scene in a new or empty directory. Keep the directory together when you move it. All media paths are relative to `scene.fx`.

```sh
fx import "local shot.mp4" -o take
fx frame take/scene.fx -a 0 -o start.png
fx check take/scene.fx --ids --audio
```

A movie produces `frames/00000.png` onward and a `back` plate. If there is audio, a `bed` sample plays `audio.wav` from scene time zero. The single JSON reply gives the scene path, output size, fps, frame count, duration in seconds, source offset and whether a sound cue was written. Compare `source.size` and `source.fps` with the output values to see scaling and cadence changes. For a path beginning with a dash, use `fx import -o take -- "-my clip.mp4"`.

Only movie input needs FFmpeg. Use a local executable on PATH or set `FX_FFMPEG` to its path. The decoder needs [seekable fd input](https://ffmpeg.org/ffmpeg-protocols.html#fd), framecrc, the input codecs and the standard fps, scale and audio resampling filters. Tested with FFmpeg 9.0.2. No ffprobe is needed. After import you can use `frame`, `inspect`, [passes](passes.md), [batch](batch.md) and AVI rendering with just `fx`.

## Add a synchronized hit

Run in the project root with the [rail shot](../showcase/rail.mp4). Its beam reaches the target at 850 ms. Cut 50 ms off the front and the contact lands at 800 ms, frame 24 at 30 fps. The commands below lower the original sound by 2 dB and add a blue flare, flying shards and a short crack at that mark.

```sh
fx import showcase/rail.mp4 -o take --from 50ms --dur 1.9s --fps 30 --size 450x300
fx patch take/scene.fx bed.gain_db=-2 --in-place
cat >> take/scene.fx <<'FX'
mark hit 24f
point tip -1.24,1.17,.06
flash facet at=hit pos=tip dur=95ms color=#79e6ff accent=#ffffeb power=.78 radius=.96 angle=67
shards ice at=hit pos=tip dur=670ms count=17 width=.36 color=#28abef accent=#dbffff direction=-.75,.95,.28 speed=11 spread=45
sfx chip crack at=hit dur=150ms gain_db=-7 pitch=6 pan=-.16
FX
fx inspect take/scene.fx -a 0,hit-1f,hit,hit+4f,hit+8f,hit+13f,end -o proof
fx render take/scene.fx -o contact.avi
```

Open `proof/sheet.png`, listen to `proof/mix.wav` and check cue times in `proof/report.json`. For your own shot, change the point and the mark. Try `fx frame take/scene.fx -s hit.at=26f -a hit -o later.png`. Moving `hit` shifts all three additions together. The footage and its sound stay on their original clocks. Use [plate placement](plates.md#place-animate-and-retime) for screen-space adjustment.

## Choose a cut

- Use a self-contained MP4, MOV, AVI or WebM. The first video stream excluding cover art sets the length. The first audio stream must be mono or stereo. Use `--no-audio` to skip it. A missing track produces a silent scene.
- Specify `--from` and `--dur` in seconds, milliseconds or frames at the **output** fps. The default starts at zero and runs through the video. The decoder reads forward from the beginning, so long offsets cost more. The maximum offset is one hour.
- The default fps is the nearest integer to the decoded nominal rate. For example, `30000/1001` becomes 30. Use `--fps 24` to choose a different rate. The [fps filter](https://ffmpeg.org/ffmpeg-filters.html#fps) drops or repeats pictures using presentation timestamps, including for variable-rate input. It does not change audio speed. Movie durations round to the nearest whole frame, at least one frame. A rounded explicit length appears alongside `requested_duration`. Selections that need more frames than available fail.
- Video and audio share a clock. `source.video_start` and `source.audio_start` are first decoded timestamps in seconds before the cut, at the respective frame and sample resolutions. These can include codec priming. A late video holds its first picture at the start. [Audio resampling](https://ffmpeg.org/ffmpeg-resampler.html#Resampler-Options) preserves leading silence. The 48 kHz float WAV keeps the source channel count and is trimmed or padded with silence to the picture duration.
- Default to the decoded dimensions. `--size WIDTHxHEIGHT` stretches the image to fit. Choose the display size explicitly for non-square pixels. Plates use 8-bit RGBA as decoded by FFmpeg. Use SDR sources. There is no HDR tone mapping or color-managed interchange here.

## Start with a still or a sound

```sh
fx import "still image.png" -o photo --dur 3s
fx import sound.wav -o sound --from 100ms --dur 500ms
fx inspect sound/scene.fx -o listen
```

PNG and WAV use native readers and default to 60 fps. A still keeps the original PNG and defaults to two seconds. Use `--size` to change its display size. A WAV creates a sound-only scene, cuts at source sample boundaries and preserves the rate, channel count and sample format. Supported WAVs are mono or stereo 8/16/24/32-bit PCM or 32-bit float through 384 kHz.

## Limits and recovery

Use one ordinary local file. URLs, playlists, stdin and symlink inputs are excluded. The decoder receives only the opened file, with a fixed demuxer, the fd input protocol and [external MOV tracks disabled](https://ffmpeg.org/ffmpeg-formats.html#mov_002fmp4_002f3gp). Keep inputs stable until the command finishes.

- Source limits are 1 GiB per movie with up to 64 streams, 64 MiB per still and 256 MiB per WAV.
- Pictures allow up to 4096 pixels per side and 9 megapixels. Output dimensions start at 16 pixels. Use 1–240 fps and a scene duration of 10 ms through 60 seconds.
- The plate limit is 4096 PNGs and 4 GiB total, plus space for sound. Reduce `--dur`, `--fps` or `--size` for a smaller working set.
- Conversion writes to a temporary sibling and publishes the completed directory in one rename. A failed conversion leaves the original and existing files alone. A forced interruption can leave a hidden temporary directory. Retry the import in a fresh location.
