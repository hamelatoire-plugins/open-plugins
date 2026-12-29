---
status: accepted (built)
---

# An octave guard for weak low notes, and fine tuning for stiff strings

Two switches, both off by default so that old sessions send the same MIDI. With both off, the detector gives the same bits as before.

- **Octave guard** (`octave-guard`) reads a low note whose fundamental is weak at its own octave.
- **Fine tuning** (`fine-tuning`) takes a stiff string's sharpness off a held note, in the pitch bend and in the readout.

The ideas are from Open Bass Pedalboard ([its ADR 0034](../../../open-bass-pedalboard/docs/adr/0034-bass-synth-tracking-and-sound.md) and [its ADR 0049](../../../open-bass-pedalboard/docs/adr/0049-tuner-stiffness-and-tracking.md)).

## The octave guard isn't the pedalboard's

The pedalboard takes the octave below when it holds a tenth of the picked pitch's power. That was measured here and fixes nothing: where this detector reads an octave high, the fundamental holds less than that. The pedalboard gained by replacing zero crossings, which this plugin never used. Open Auto Pitch found the same (its ADR 0021).

A wave with a weak fundamental nearly repeats after half its period, and the detector settles for that. The guard compares how well the wave repeats there and after the whole period, and takes the whole one when it's better by 3% of the energy (`detect_guarded` in `crates/pitch-detect`). Readings in the wrong octave, on synthesised strings with weak odd harmonics:

| Signal | Off | The pedalboard's guard | This guard |
|---|---:|---:|---:|
| Fundamental at 20% of the second harmonic, bass | 55% | about 50% | 0% |
| The same at 15% | 100% | not measured | 0% |
| The same at 10% | 100% | 100% | 67% |
| A true octave, clean, with noise 20 dB down, or over a string an octave lower 20 dB down | 0% | 0% | 0% |
| A true octave over a string an octave lower, 14 dB down | 0% | 0% | 100% |

The last row is why it's a switch: a low string left ringing can be read instead of its octave. A threshold of 1% would fix the 10% row, but fails with a string 20 dB down.

- It only answers in the lowest octave of the chosen range, where strings do this.
- **Just after a pluck, the frame is part silence and hides the octave below.** So a reading in the octave above, which could be wrong, waits until the frame is full. Those notes then sound as late as the window says for the range, about 50 ms later than without the guard at worst.

## Fine tuning

The upper partials of a stiff string are sharp and pull the detector up, by about 5 cents at the stiffness the pedalboard assumed (2e-4). Its stretch fit finds the fundamental, but needs 0.4 s of a steady note, too slow for notes and useless in a bend. So the fast reading still drives everything, and `src/fine.rs` takes off the difference between the two, which stays the same while the string rings.

| Note | Off | On |
|---|---:|---:|
| Low B (30.9 Hz) | +5.0 cents | +0.1 |
| Low E on guitar (82.4 Hz) | +4.9 cents | +0.1 |

- The correction starts at zero with each new note, and is measured again every 0.4 s while the pitch holds within 10 cents. Bends and vibrato keep the last one.
- The fit moved from the pedalboard into `crates/pitch-detect`, unchanged. It listens at about 12 kHz here, which costs 70 µs each time instead of 300 at 48 kHz, at any sample rate.

## Considered Options

- **On by default:** better notes on many basses, but a saved session could play other notes.
- **One switch for both:** the guard has a price, a ringing string, that the fine tuning doesn't.
- **The fit's own pitch for the bend:** it's 0.4 s behind the player.

## Consequences

- `src/pitch.rs`, the copy of the tuner's detector ([ADR 0001](0001-rust-nih-plug-and-a-copy-of-the-tuner.md)), is gone. `PitchDetector::down_to` in the crate sizes the frame from the range.
- The converter's tests hold both: `the_octave_guard_plays_weak_low_notes_at_their_own_octave`, `the_octave_guard_leaves_a_line_with_octaves_alone`, `fine_tuning_reads_a_stiff_string_in_tune` and `fine_tuning_still_follows_a_bend`.
- Real strings haven't been tried. How weak a fundamental gets, and how stiff a string is, are assumed.
