---
status: proposed
---

# Shimmer reverb: a reverb whose repeats climb an octave, with the lows kept out of the loop

Shimmer is a reverb where each repeat of the tail is pitched up, so the tail rises into air and sparkles. The usual form (Eventide's, and the one most people mean) is a **shimmer send**: the reverb's wet output is pitch-shifted up and fed back into the reverb's input, so every pass through the loop goes up another interval. This ADR sets the design and the build order. Nothing here is built on `main` beyond the skeleton.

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

**Pitch shifter:** a granular shifter, two overlapping Hann-windowed grains of about 50 ms, read at the shifted rate. The grains give a fast, cheap pitch change with a known, bounded smear, and they are allocated in `activate`. The alternative, a phase vocoder, sounds cleaner on sustained tones but adds a window of latency inside the loop and costs more CPU per line. **Open question** (see below): whether the granular shifter is clean enough on a bass tail, or whether to borrow the pedalboard's shifter instead.

**Controls (`ShimmerParams`):** Mix, Shimmer, Interval (semitones: 12, 19, 24), Decay, Low cut, High cut, Output. Every parameter has an id that is saved in sessions, so the ids are fixed from this first release.

**Architecture:** a single crate, the same layout as `open-reverb`: `src/lib.rs` (parameters, the plugin, the host wiring), `src/shimmer.rs` (the engine), later `src/loop.rs` (the network and the shimmer send) and `src/grain.rs` (the shifter). The editor comes later and follows `open-reverb`'s advanced/simple views (its ADR 0017). The installers, the AU through clap-wrapper and the CI come from `open-reverb` once the sound is settled, so that this repository's first PR is the design and skeleton only.

## Consequences

- The shimmer has a fixed low-end rule, testable: no energy below the send's high-pass climbs in the loop (`the_lows_never_climb`, to be written with the loop).
- Its decay is bounded by construction: loop gain stays below 1 at every setting (`shimmer_always_decays`, to be written).
- Mix 0 is bit-transparent (`mix_zero_is_bit_transparent`, already in the skeleton), with no latency reported.
- The shifter's grains are the only thing that can sound worse than `open-reverb`. Listen on a real bass before calling it done, as the pedalboard's rules require: the tests check levels, decay and stability, not whether the shimmer sounds right.

## Plan

1. **This PR:** the design note, the plugin skeleton (parameters, a placeholder engine, both plugin formats, the standalone binary), and the tests that the skeleton can pass. It builds, and it does nothing audible yet.
2. **Loop:** the 16-line network from `open-reverb` (copied with its licence intact; a fix there goes there too), with the low cut and the high cut on the wet and the input.
3. **Shimmer send:** the granular shifter, the high-passes either side of it, the gain cap, and the tests named above.
4. **Editor:** the advanced/simple views, the shimmer display (a bar for the interval, a line for the decay).
5. **Release:** installers, the AU, CI and the `site/` page, copied from `open-reverb`.

## Open questions

- Is the granular shifter clean enough on a bass tail? Decide by listening, not by the tests, before step 3 is accepted.
- Should Interval also offer a fifth below for the fullness? Not in this ADR: a shifter down would put sub energy back in the loop.
- Freeze with a shimmer: a frozen loop with the shimmer on would climb forever, so freeze would have to turn the shimmer off. Left for step 2.
