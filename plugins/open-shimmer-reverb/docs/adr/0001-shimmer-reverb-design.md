---
status: accepted (built)
---

# Shimmer reverb: a reverb whose repeats climb an octave, with the lows kept out of the loop

Shimmer is a reverb where each repeat of the tail is pitched up, so the tail rises into air and sparkles. The usual form (Eventide's, and the one most people mean) is a **shimmer send**: the reverb's wet output is pitch-shifted up and fed back into the reverb's input, so every pass through the loop goes up another interval. This ADR sets the design. [ADR 0002](0002-a-send-that-keeps-its-energy.md) says how the loop, its level and the shifter are built.

## Context

The family already has a reverb: `open-reverb` (29 modes on a 16-line feedback delay network, a plate tank and a gated tap cloud, with freeze and ducking). Its modes are generic and it has no pitch in the loop. The pedalboard (`open-bass-pedalboard`) has a reverb too (ADR 0018, denser in ADR 0032), a Low cut of about 190 Hz on its input, and a pitch shifter (ADR 0057) whose latency is two periods of the lowest note.

Bass is the hard part. A pitch shifter in a loop that repeats forever has to be checked for three things a guitar does not raise:

1. **Lows climbing.** A 41 Hz low E shifted up an octave is 82 Hz. Each repeat of a bass note going round the loop moves it up again, and the sum of repeats can pile energy into the low mids. A shifter that also lets sub content in can create energy that was never played.
2. **Feedback that never ends.** A shifted repeat is added to the loop, so the loop gain must stay below 1 with the shimmer on, or it runs away into the highs.
3. **Latency.** The pedalboard's shifter reports its latency to the host. A shifter inside a reverb loop is different: the loop is already a delay, and the wet path's extra smear is part of the sound, not a delay the host must compensate.

## Decision

**Shape of the effect:**

- **Signal:** input → input low cut (default 200 Hz) → reverb network → wet output → wet high cut (default 9 kHz) → **shimmer send**: a high-pass (default 200 Hz) on the wet, a pitch shifter up by the chosen interval, a gain set by **Shimmer** (0 to 90%) → added back into the reverb input. The dry signal is the input, never delayed, and mixed with the wet by **Mix** as in `open-reverb`.
- **Interval:** up an octave by default (+12 semitones). Other choices: a fifth above (+19) and two octaves (+24). Always up. Shifting down would put sub energy into the loop, which is the bass problem above.
- **The lows never enter the shifter.** The shimmer send's high-pass is at least 150 Hz, so a bass note is never pitched while it is low. The shifter only ever sees the wet tail above that, and the output of the shifter is high-passed again before it re-enters the loop. This is what keeps the low end solid.
- **Loop gain:** the shimmer gain is capped at 0.9, and the reverb's own RT60 (**Decay**, default 3 s) sets the loop's decay as in `open-reverb`. Every loop stays below 1, so the shimmer always decays. Freeze is not in this version.
- **Latency:** none reported (`set_latency_samples(0)`). The shifter's grains add smear inside the loop, which is part of the sound. Mix 0 is bit-transparent, so the dry path is never touched.

**Pitch shifter:** granular, two overlapping grains with a raised-cosine window, allocated in `activate`. A phase vocoder is cleaner on some sounds, but adds a window of delay to each round and costs more. The pedalboard's shifter follows one note at a time, and a reverb's tail is many at once.

**Controls (`ShimmerParams`):** Mix, Shimmer, Interval (semitones: 12, 19, 24), Decay, Low cut, High cut, Output. Every parameter has an id that is saved in sessions, so the ids are fixed from the first release.

**Freeze is left out.** A frozen loop with the shimmer on would climb for ever.

## Consequences

- The shimmer has a fixed low-end rule, testable: no energy below the send's high-pass climbs in the loop (`the_lows_never_climb`).
- Its decay is bounded by construction: loop gain stays below 1 at every setting (`the_shimmer_always_decays`).
- Mix 0 is bit-transparent (`mix_zero_is_bit_transparent`), with no latency reported.
- The shifter's grains are the only thing that can sound worse than `open-reverb`. Listen on a real bass before calling it done, as the pedalboard's rules require: the tests check levels, decay and stability, not whether the shimmer sounds right.
