# Carmine cut

[Atlas](atlas.png) · [Timing, UVs and events](manifest.json) · [Stereo mix](mix.wav) · [Editable scene](../../examples/strike.fx)

Play all **96 frames at 60 fps** once (1.6 seconds). The blade sweeps from upper right to lower left. To put the flash on a target, align the point near **(120, 106)** in the 252×168 tile with the contact position. Keep this anchor fixed throughout the swing.

1. Import the 2032×2040 PNG as sRGB with straight alpha. Use source alpha over the background. Disable mipmaps to keep neighboring frames out of the filter.
2. Start the 48 kHz, 24-bit stereo WAV and animation together at zero. For a playback position of `n` stereo sample frames, draw `frames[floor(n / 800)]`. Stop at 76,800. The transparent lead and tail preserve the audio timing.
3. Use the frame's `rect` in pixels or `uv` as normalized left, top, right, bottom. Both count from the top left and exclude the one-pixel padding.
4. Trigger contact when playback crosses the `hit` mark at sample **24,000** (frame **30**, 500 ms). The sound events are already in the mix.

## Rebuild or edit

Run from the project root. The only scene override slows the cinders so their tips stay inside the tile. Change `cinders.speed` to tune the spread or add `--set blade.width=.7` for a heavier stroke.

```sh
fx atlas examples/strike.fx --set cinders.speed=6.7 \
  --size 252x168 --columns 8 --padding 1 --samples 3 --shutter .55 \
  --wav -o carmine
```
