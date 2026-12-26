# strike-sound

Offline, deterministic stereo effects at `SAMPLE_RATE = 48_000` Hz. All times are in seconds unless the name specifies another unit. Each pair of floats is one frame in left, right order.

```rust
use strike_sound::{Cue, SAMPLE_RATE, validate, mix, stem};

fn main() -> Result<(), String> {
    let base = std::path::Path::new(".");
    let cue = Cue { id: "strike".into(), kind: "impact".into(), start: 0.25,
                    duration: 0.6, seed: 7, ..Cue::default() };
    validate(&cue)?; // parameter checks only, no file access
    let layer = stem(&cue, 2.0, base)?; // Vec<[f32; 2]> with leading silence
    let out = mix(&[cue], 2.0, base)?; // Mix { samples, report }
    assert_eq!(layer.len(), 2 * SAMPLE_RATE as usize);
    assert_eq!(out.report.clipped_frames, 0);
    Ok(())
}
```

Both renderers take a timeline length in seconds (f32) and a base directory (`&Path`) for relative WAV paths. Both return `Result<_, String>`. Each timeline has exactly `round(length * 48000)` frames, including silence. Dry audio and tails are cut at the end with a short fade. Stems contain post-effects floats before master limiting, so they can exceed ±1. Sum in cue order to reconstruct the pre-master. The linked stereo limiter caps sample peaks at 0.97 without changing timing.

## Cue JSON

```json
{"id":"swing","kind":"whoosh","start":0.12,"duration":0.38,"seed":12,"pitch":-3,"pan":-0.15,"reverb":0.09}
```

```json
{"id":"foley","kind":"sample","path":"takes/hit.wav","trim_start":0.4,"trim_end":1.3,"duration":0.9,"reverse":true,"fade_out":0.04,"gain_db":-4}
```

`Cue` derives Clone, Debug, Serialize and Deserialize. Use `..Cue::default()` in Rust. Unknown keys fail. Validation requires nonempty strings for `id` and `kind`. Mixing requires unique IDs. `KINDS` lists the supported names.

In Rust or JSON, an optional `pan_curve`, `width_curve` or `gain_db_curve` replaces the corresponding scalar. Each `Curve` holds 1–128 pairs of normalized time and absolute value. Times must increase strictly within 0–1. Values follow the scalar ranges below. Linear interpolation is the default. Set `smooth` to ease each segment with cubic smoothstep.

```json
{"id":"motor","kind":"wind","pan_curve":{"keys":[[0,-0.9],[1,0.8]],"smooth":true},"width_curve":{"keys":[[0,1.2],[0.85,0.1]]}}
```

For the same effect in a scene, use `sfx motor wind dur=1s pan=~-.9,.8 width=0:1.2,.85:.1`. The scene default for `dur` is 600 ms. The standalone Rust default for `duration` is one second.

| Kind | Sound and timing |
| --- | --- |
| whoosh | Air displacement with a passing whistle and a peak near 60% |
| impact | Close smack, dropping body resonance and sub thud |
| crack | Short, dry splintering snap |
| metal | Struck metal with inharmonic ringing |
| debris | Scattered rubble, diminishing bounces |
| rumble | Continuous, low, turbulent shaking |
| thunder | Lightning report, distant reflections and rolling bass |
| charge | Rising energy and accelerating pulses, peaks near the end |
| zap | Electrical arc with a sharp downward sweep |
| fire | Roaring flame, hiss, scattered pops |
| wind | Continuous gusts and buffeting |
| glass | Brittle fracture and falling shards |
| sample | Local mono/stereo WAV up to 384 kHz, packed PCM 8/16/24/32-bit or float32 |

| Field | Default | Meaning |
| --- | --- | --- |
| start | 0 | Timeline offset of dry onset, ≥ 0 |
| duration | 1 | Positive source duration before speed changes. For WAV, selects up to this much audio from trim_start |
| seed | 0 | u64 variation seed. Independent of order, ID and timeline position |
| path | absent | Required for sample, absolute or relative to base |
| trim_start, trim_end | 0, absent | WAV source in-point and optional exclusive out-point in seconds. Stops at file end |
| speed | 1 | Playback rate, 0.125–8. At 2, plays the selection in half the time |
| pitch | 0 | Semitones, −36 to 36. Synth pitch preserves time. WAV uses varispeed, so +12 doubles playback rate in addition to speed |
| reverse | false | Reverse the dry selection before processing |
| gain_db | 0 | Output gain in dB, −96 to 24 |
| pan | 0 | −1 left through 0 center to 1 right |
| width | 1 | 0 mono, 1 original, up to 2 widened |
| fade_in, fade_out | 0 | Dry edge fades in playback seconds. Safety tapers of up to 16 frames in and 120 frames out reduce clicks |
| highpass_hz, lowpass_hz | absent | Optional 12 dB/oct filters, 10–22000 Hz. High-pass frequency must be lower than low-pass |
| bass_db, mid_db, treble_db | 0 | Low shelf at 180 Hz, bell, high shelf at 4500 Hz, each ±18 dB |
| mid_hz | 1200 | Bell center, 40–16000 Hz |
| drive | 0 | 0 bypass to 1 saturated |
| threshold_db, ratio | −18, 1 | Linked compressor threshold (−72 to 0 dBFS), ratio 1–20 (1 bypass) |
| echo, echo_ms, feedback | 0, 180, 0.32 | Send 0–1, ping-pong delay 5–2000 ms, feedback 0–0.9 |
| reverb, decay | 0, 1.4 | Room send 0–1, decay to −60 dB in 0.1–8 seconds |

## Timing and signal path

Timeline length and source duration range from one frame to 600 seconds. Start and fade lengths range from 0 to 600 seconds. A reversed synth also fits within 600 seconds after speed changes. A short impact decays naturally even when its source window is longer. For a timed whoosh, place the cue about 60% of its playback length before contact.

Source selection, speed, pitch and reversal precede filters, EQ, drive, compression and fades. Echo feeds the room. Both can ring past the dry selection. The final pan, stereo width and gain apply to the entire layer. Leave space at the end for natural decay.

At frame `i` relative to the cue onset, curves use `i / dry_frames` after trim and playback rate conversion. Reversal keeps the automation running forward. Truncation leaves the clock intact. Hold the nearest endpoint beyond the keyed interval, including the final value during the effects tail. Gain interpolates in dB. Pan uses equal-power center gains of `sqrt(1 − pan)` and `sqrt(1 + pan)`. Stereo side gain scales with width and the smaller of the two center gains.

## Reading the report

`Mix.report` serializes to a compact object. `frames` counts stereo pairs. `peak`, `rms`, `peak_db`, `rms_db`, `crest_db` and `peak_time` describe the master. The dB floor is −160. `pre_limit_peak` and `pre_limit_clipped_frames` measure the unprotected sum. `limited_frames` counts frames under gain reduction. `clipped_frames` counts output frames where either channel exceeds ±1.

Each entry in `cues` identifies the layer and reports `start`, `onset` (first frame above 1% of its peak), `peak` and `peak_time`. The scheduled `dry_end` can exceed the timeline. `truncated` flags a dry region or modeled effects tail that extends past the timeline. Times are absolute seconds. Silent signals have null onset and peak times.
