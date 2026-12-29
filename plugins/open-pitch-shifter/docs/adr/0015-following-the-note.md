---
status: accepted (built)
---

# Follow note shifts one note at a time, in tune down to a low B

The grains ([ADR 0003](0003-granular-pitch-shifting.md)) hold less than two periods of a low bass note at their default size, so they can't carry its pitch well. *Follow note* (`follow`, a new parameter) shifts with pitch-synchronous overlap-add instead: it tracks the note and cuts the grains at its periods. It's off by default, and off, the output is the grains' own bit for bit, so saved sessions sound the same.

The idea is from Open Bass Pedalboard ([its ADR 0057](../../../open-bass-pedalboard/docs/adr/0057-pitch-shifter-and-harmonizer.md)). The code is Open Formant Shifter's, moved unchanged into `crates/psola`. `src/engine.rs` chooses between it and the grains.

## What was measured

Synthesised bass plucks with eight harmonics at 48 kHz, in cents off the target. The grains are at their default 60 ms with Correlate on:

| Note, shift | Grains | The pedalboard's shifter | `crates/psola` |
|---|---:|---:|---:|
| Low B, -12 | -157 | -2.0 | -0.3 |
| Low B, -2 | 204 | -1.9 | 0.3 |
| Low B, +7 | 46 | -0.8 | 0.9 |
| Low B, +12 | 69 | -1.3 | -0.9 |
| Low E, -5 | -44 | -1.1 | -0.1 |
| Low E, +12 | 13 | -1.6 | -0.5 |
| A1 (55 Hz) and up, up to an octave | under 1 | under 2 | under 0.5 |

From A1 up the grains are already in tune, so the gain is on the lowest strings. With the fundamental at 15% of its usual level the results were as close.

## The formants go up with the note, and stay when it goes down

Left in place, as in the pedalboard, the formants cost level on the way up: 11 dB an octave up and 29 dB two octaves up on a low E. Moved with the note, the level holds within 0.2 dB, and the sound is transposed whole, as the grains do it. Going down, moving them would cut each grain short and lose the lows, 4 to 7 dB at an octave, so they stay, which costs 1 to 2 dB. At no shift both are the same, so the Pitch knob crosses zero smoothly.

## Considered Options

- **The pedalboard's own shifter, in a crate:** its marks sit on whole samples, so it's 1 to 2 cents off. It puts out nothing usable at +24, and with no shift it doesn't pass the input through exactly, which this plugin promises.
- **Longer grains:** 200 ms holds six periods of a low B, but the latency is 110 ms and attacks smear.
- **A phase vocoder:** it would handle chords as well, at 85 ms or more. Still possible later.
- **Switching by itself when it hears one note:** the latency would have to change while playing.

## Consequences

- It needs one note at a time, from 25 to 1000 Hz. Chords, drums and mixes come out rough.
- Grain size, Jitter and Correlate do nothing while it's on, and are dimmed.
- The latency is two periods of 25 Hz, 80 ms, whatever the note. Switching reports the change as Grain size does ([ADR 0005](0005-latency-is-half-a-grain-and-the-search.md)).
- Switching while playing keeps the old shifter going for 0.2 s while the new one fills up, then crossfades (`switching_shifters_leaves_no_gap_and_no_click`).
- It costs about four times the grains' CPU, 10 ms for each second of audio.
- Not yet heard on a real bass: the plucks measured are periodic, which flatters any method that follows the period.
