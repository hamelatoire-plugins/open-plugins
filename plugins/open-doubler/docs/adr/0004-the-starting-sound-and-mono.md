---
status: accepted (built)
---

# It starts with a copy on each side, and is checked in mono

A new instance is a take with two more beside it: one 17 ms late, 9 cents flat and 80% left, the other 26 ms late, 7 cents sharp and 80% right, both at -5 dB. They drift by up to 3 ms and 5 cents, between a low cut at 120 Hz and a high cut at 12 kHz. Voices 3 and 4 are off, set to join them nearer the middle. **These values were chosen from measurements, not by ear.** The owner's listening check settles them before the first release.

- **No two voices share a delay or a detune,** so their notches in the sound don't line up.
- **The low cut** leaves the low end to the dry sound, where a copy would make it uneven in mono.
- **A voice is made from the take in mono,** (L + R) / 2, and panned with the same power everywhere. So it's where the picture shows it, whatever the input. A stereo take keeps its width in the dry sound only.
- **A mono track** plays exactly the stereo output folded down, (L + R) / 2. A mono track that the host lets go stereo gets the copies in stereo (`a_mono_take_is_spread_on_a_stereo_track_and_folded_down_on_a_mono_one`).

## In mono

Any copy of a sound combs it when the two are added. Folded down, each starting voice is 9 dB under the dry sound, so together they can add 4.6 dB to a tone or take 10.7 dB away. The detune and the drift keep that moving, so no part of the range stays hollow. Measured:

| | Folded to mono, against the take |
|---|---|
| Noise, the whole range | +0.4 dB |
| Noise, by thirds of an octave from 50 Hz to 20 kHz, over 30 s | -0.1 to +0.8 dB |
| A held tone from 220 Hz to 1 kHz, every 50 ms | +0.4 dB at the median, +4.3 dB at most, -8.4 dB for a moment |
| The same with no detune and no drift | from -4.5 to +4.3 dB, and it stays there |

The left side on its own does about the same, so this isn't the fold-down's doing: it's the sound of doubling. `folded_to_mono_the_starting_sound_stays_even` holds the first two rows.

## Considered Options

- **Flip one side's polarity, so the copies cancel in mono:** the fold-down is then the dry sound alone, but the copies vanish on a phone and sound hollow in the middle of two speakers.
- **Copy each side of a stereo take apart:** keeps its width in the copies, but then a voice's pan isn't where it's heard.
- **All four voices on:** wider, but the attacks smear, and on a lead it's an effect more than a double.

## Consequences

- A tone in a voice with *Drift* and *Detune* at zero has fixed notches in mono, as with any delay. The README says so.
- Changing the starting sound after the first release changes no saved project, since hosts save every parameter. The first preset holds the same values (`a_preset_names_only_parameters_there_are_and_the_first_is_the_starting_sound`).
