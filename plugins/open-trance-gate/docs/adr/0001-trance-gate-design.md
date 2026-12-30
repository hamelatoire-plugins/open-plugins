---
status: accepted (built, except the clean lows)
---

# A tempo-synced trance gate for bass

Open Trance Gate chops the level of a bass line into a rhythm that follows the song's tempo: a
pattern of steps, each open or closed, with the edges smoothed so the gate chops rather than
clicks. The gate, its patterns, the slicer (ADR 0002) and the window (`src/editor.rs`) are built. The
clean lows are not.

## Scope of v1

- **Pattern gate:** a row of steps that repeats from the start of every bar, locked to the host's
  transport, so it lines up with the bar on every playback, the same way the tremolo's synced LFO
  does (see the Open Tremolo ADR 0004). The bar line and the bar's length are the host's, so a
  pattern is cut short in 3/4.
- **Six built-in patterns** (`Pattern` in `src/gate.rs`): Straight, Dotted, Triplet, Swing, Offbeat
  and Gallop. Each has its own grid, 4, 6 or 8 steps a beat, because a triplet and a swing don't fall
  on sixteenths. The window has a button for each, and no steps the user can edit yet.
- **Step on/off** from the pattern, with a **depth** from
  0% (bit-exact bypass) to 100% (the closed steps go to silence).
- **Edge smoothing:** each gain change slews over a fixed time so no step clicks. Default 3 ms
  attack and 3 ms release; the same slew used by Open Tremolo's gains (1.5 ms) is too short for
  a bass, where a 25 Hz cycle is 40 ms.
- **Zero latency**, mono or stereo, no allocation on the audio thread.

## Following the host

`src/song.rs` works out every sample's place in the bar from the host's position at the block's start,
so the block size changes nothing. A loop that goes round inside a block is followed on its own sample,
from the loop's range. After a jump the gate is where the new position says, through the same smooth
edge. Without a tempo it uses 120 BPM, without a time signature 4/4, and without a position it counts
from where playback started. Stopped, the gate is open.

## The slicer

It reorders the bar's eighth notes, before the gate, and adds no latency because it only looks back.
ADR 0002 has its design.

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
- Do the six patterns sound right on a real bass, Swing's and Offbeat's lengths above all?
