---
status: proposed
---

# A tempo-synced trance gate for bass

Open Trance Gate chops the level of a bass line into a rhythm that follows the song's tempo: a
16-step pattern per bar, each step open or closed, with the edges smoothed so the gate chops
rather than clicks. It's a new effect, so this note records the design and the open questions
before the DSP is built out. The skeleton in this repository builds and tests the core pattern
and smoothing; the editor and the slicer are not built yet.

## Scope of v1

- **Pattern gate:** 16 steps per bar at a fixed 1/16 grid, locked to the host's transport (the
  step is `floor(bar_position * 16) mod 16`, so it lines up with the bar on every playback, the
  same way the tremolo's synced LFO does, see the Open Tremolo ADR 0004).
- **Step on/off** from a built-in pattern (one factory pattern to start), with a **depth** from
  0% (bit-exact bypass) to 100% (the closed steps go to silence).
- **Edge smoothing:** each gain change slews over a fixed time so no step clicks. Default 3 ms
  attack and 3 ms release; the same slew used by Open Tremolo's gains (1.5 ms) is too short for
  a bass, where a 25 Hz cycle is 40 ms.
- **Zero latency**, mono or stereo, no allocation on the audio thread.

## The slicer (later, not v1)

A slicer reorders the audio into slices and plays them in a new order. That needs a buffer of
the last bar and a re-timing step, which adds latency or a buffer that drops out on tempo changes.
It is a separate ADR when it's designed. v1 ships the gate only, so the first release has
no latency and no buffer.

## Keeping the low end solid

A bass note's body sits from about 40 Hz to 300 Hz. Hard gating a note at 25 Hz would sound like
distortion, not a gate, so the design has three rules:

1. **Edges are smooth, not hard.** A 25 Hz cycle is 40 ms long, so a 3 ms edge still bends the
   sub's waveform during a step change. The default is a starting point; the tests check that no
   step is a jump, and how it sounds on a real bass is the first open question.
2. **Optional clean lows.** A Linkwitz-Riley crossover (Open Tremolo's harmonic mode uses the same
   fourth-order LR) at about 120 Hz lets a blend of the lows pass the gate ungated. The blend is
   a control in a later step; v1 gates the full band.
3. **Tests check the level and the edges, not the sound.** `cargo test` checks the pattern
   timing, the smoothing and that the pattern never produces a non-finite sample. Listening
   on a real bass is the final check.

## Considered options

- **Gate the whole band with a hard edge:** simplest, but clicks and loses the low end.
- **Crossfade the pattern in the time domain on a fixed buffer:** adds latency; rejected for v1.
- **Use a sidechain or envelope to trigger the gate:** a different effect (the noise gate); not
  this one.

## Open questions

- Is 3 ms the right default edge on a real bass, or is the lowest-note cycle the better minimum?
- Does the clean-low blend belong in v1 or in the first follow-up?
- Factory patterns: a straight 1/16, a dotted, a triplet, and a swing. Which to ship?
