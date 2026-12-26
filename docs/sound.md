# Cut and move a sound

A scene can contain just sound. Try the [airlock](../examples/airlock.fx) with headphones. The valve opens on the left, the door crosses the listener and narrows as it hits the stop, then two catches lock on the right.

```sh
fx new airlock -o door.fx
fx inspect door.fx -o first
```

Listen to `first/mix.wav`. In `first/sound.png`, read left and right above the spectrum. The gold line marks `hit` at 1.35 s. For a quick level check without writing files, use `fx check door.fx --audio`.

## Change just the motion

`travel` is the shared pan curve for the motor, rail, piston, rotor and rollers. Reduce the distance they travel, keeping all latch and purge cues intact.

```sh
fx compare door.fx -s travel.value=~-.35,.35 -o closer
fx patch door.fx travel.value=~-.35,.35 -o near.fx
fx audio near.fx -o near.wav --stems layers
```

Compare `closer/before.wav` and `closer/after.wav`. The report lists affected controls by cue, including edits through a shared `let`. For a single audition, pass `-s motor.pan=0` directly to `fx audio`. To return a control to its default, use `-s motor.pan=~`.

For several edits, keep the scene open in a [session](#session). For repeatable deliveries or approval gates, use the same `set`, `audio` and `inspect` commands in [durable passes](passes.md).

## Curves

```text
scene "Passing charge" dur=1.6s
mark hit 1s
sfx coil charge at=hit-800ms dur=800ms pan=~-.85,.7 gain_db=0:-8,.7:-3,1:-7 width=1.6,.8,.1
sfx contact impact at=hit dur=500ms pan=.7 gain_db=-5
```

| Control | Range | Default | What changes |
| --- | --- | --- | --- |
| `pan` | −1 to 1 | 0 | Left through center to right, with equal-power panning of the center signal |
| `width` | 0 to 2 | 1 | 0 folds to mono, 1 retains the source spread at center, 2 doubles the side component |
| `gain_db` | −96 to +24 dB | 0 | Level after cue effects, interpolated in decibels |

Use a number, up to 128 comma-separated values, or strictly increasing `time:value` pairs. Bare values are evenly spaced. Prefix the list with `~` to ease into and out of each key. Otherwise segments are linear. The first and last values hold outside the keyed interval. Hard pans collapse the stereo spread and a mono input needs stereo content, such as room reflections, for width to affect it. Use `mute=true` for silence. For a quick reference use `fx spec sfx.pan,sfx.width,sfx.gain_db`.

Key time runs from 0 to 1 over **dry playback**. The mixer samples the curves every stereo frame at 48 kHz. A key at 0.5 on a 200 ms playback lands exactly 4,800 samples after the cue starts. A shorter preview cuts the sound at the scene boundary without speeding up the movement. `reverse=true` reverses the source while the keys still play forward. Echoes and room reflections move with the cue, then hold its final settings through the tail.

## Trim a local recording

```text
scene "Reversed valve" dur=1s
sfx hiss sample path="takes/vent.wav" at=100ms trim_start=200ms trim_end=1s dur=800ms reverse=true speed=.8 pitch=12 pan=~.8,-.5 fade_out=40ms
```

Paths resolve from the scene file. Use mono or stereo WAV, 8/16/24/32-bit PCM or 32-bit float, up to 384 kHz. The selection begins at `trim_start` and ends at the earliest of file end, absolute `trim_end` (exclusive), or `trim_start + dur`. Set `dur` explicitly for takes longer than the **600 ms** scene default.

WAV playback rate is `speed × 2^(pitch / 12)`. The example selects 800 ms and plays it in 500 ms, ending at 600 ms on the scene clock. For synthesized cues only `speed` changes playback length. Pitch is in semitones. Write lengths in seconds, milliseconds or scene frames, as in `fade_in=2f`. Fades use playback time.

## Session

```sh
fx session door.fx <<'END'
show motor
set motor.width=~1.5,.1 motor.pan=~-.7,.6
audio -o take.wav
undo
redo
write -o take.fx
quit
END
```

An invalid `set` leaves every control untouched. Fix the named value and continue. A session saves only when you use `write`. Named marks can drive visual and audio events together. For example, changing `hit.at` moves every event tied to that mark, including offsets through `slide`.

## Mix and verify

- Use `fx list` for source kinds, `fx spec sfx` for controls and `fx spec sfx.fire` to disambiguate a sound from a visual. The [engine reference](../crates/sound/README.md) lists units, limits and defaults. In scenes, `at` sets start and `dur` sets source duration. `force` from 0 to 4 links pitch, bass and drive. At 1 it is neutral, at 0 it mutes.
- Filters, EQ, drive and linked compression precede dry fades. Echo feeds reverb. The three curves apply after both effects. Leave space after the last event for decay. If `truncated` names a cue, extend `scene.dur` or shorten that cue or its effects.
- `fx inspect` writes `report.json` with master peak, RMS, crest factor, limiting, and per-cue start, onset, peak time and dry end. Onset is the first sample above 1% of that cue's peak. Check it against the contact mark when aligning transients.
- The 24-bit master uses a linked limiter. If `limited_frames` is positive, lower the loudest overlapping cues to preserve dynamics. Float32 stems start at scene time zero, include cue processing and sum to the pre-limiter bus in scene order. Keep their leading silence. Movies with audio and `sequence` or `atlas` with `--wav` use the same mix.
