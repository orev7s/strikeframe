# Hear a whole board

[Listen to twelve sound effects](../showcase/foley.wav) and [follow the review board](../showcase/foley.png). The [editable example](../examples/foley.batch) is built into `fx`. It uses only procedural sources. To render it yourself, start in a fresh directory.

```sh
fx batch example --audio | fx batch run - -o foley --manual
fx batch audition foley -o listen
```

Open the first command's `preview` for a board of waveforms and spectra. Play `listen/audition.wav` in the same order, left to right across each row. The whole set takes about 14 seconds. Each gold line marks that shot's `hit`. On the spindle chart, listen for the freewheel spinning before the pawl catches at the 501 ms mark.

| Board row | Listen for |
| --- | --- |
| 1 | `glass` toggle, `slide` felt tab, `shield` deflection, `flyby` cable crossing left to right |
| 2 | `vent` pressure release, `stone` landing, `spindle` ratchet, `lock` sliding plate and pin |
| 3 | `thunder` beyond a ridge, `flux` gathering energy, `scree` tumbling shale, `outage` shutdown |

## Change two sounds and keep the layers

Lower the shield arc and move the locking pin closer to center. The next pass makes individual masters and aligned float32 stems for just those two sounds. The other ten stay at their original review gates.

```sh
fx batch approve foley proof --only shield,lock -s shield:arc.pitch=-4 -s lock:pin.pan=.28
fx batch audition foley -o edits
```

Listen to `edits/audition.wav` before accepting the final pass. For example, the new shield master is `foley/shots/shield/002-finish/001-audio/mix.wav`. Its `layers` folder includes `arc.wav`. Open the reported scene for further [sound design](sound.md).

```sh
fx batch approve foley finish
fx status foley/shots/shield
```

## Read exact ranges

`fx batch audition DIR -o FRESH_DIR` returns one JSON line with absolute `wav` and `index` paths, `pass`, `clips` (count), `frames` and `duration_s`. The output folder contains only `audition.wav` and `index.json`.

- The WAV contains packed 24-bit stereo PCM at 48 kHz. Each master is copied byte for byte, including silence, at its original level and speed. A gap of 9,600 zero frames (200 ms) separates neighboring clips. There is no extra gap at either end.
- The index's ordered `clips` array gives each shot's `name`, `start` (inclusive) and `end` (exclusive). Both offsets count **stereo sample frames from zero**. Divide by `sample_rate` for seconds. For instance, `glass` covers frames 0 through 20,879 and `slide` starts at 30,480. One stereo frame is six bytes.
- Resolve each `source` against the directory containing the index's absolute `report` path. The `crc32` covers the complete source WAV, including its header. If you move a batch, run the command again to record its new location.

## Use another batch

Choose an idle [batch](batch.md) at `waiting` or `done`. Audition follows the current report's selection, order and `mix` fields. A frame-only proof has no WAV. Include `audio` or `inspect` with sound in a pass for every shot. A mixed board with missing mixes reports the affected names and stops. There is no fallback to an earlier pass.

Use a new directory under an existing parent outside the batch. The command checks the board, report, shot snapshots and relevant command receipts, then verifies each master while copying it. It publishes the two files together. It never renders, advances a gate or repairs a job. Keep the batch private on a local filesystem with file locks and atomic renames. Checksums detect accidental damage. This check covers the audio export and its provenance. Use [pass recovery](passes.md) to verify the complete job history.

Limits are 64 masters, 600 seconds each and one hour total including gaps. Only native master WAVs are accepted. The board and report may each be up to 32 MiB and each checked receipt up to 16 MiB.
