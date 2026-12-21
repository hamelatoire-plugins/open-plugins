---
status: accepted (skeleton)
---

# A frequency shifter for bass: the lows stay dry, the highs move by a fixed number of Hz

Open Frequency Shifter is a standalone plugin for bass, from the backlog item "New plugin: Frequency
shifter" on the Open Plugins Roadmap. A frequency shifter moves every partial by the same number of
Hz, which on a full-range signal turns harmonics into inharmonic, bell-like or detuned tones. On a bass
the fundamental is the pitch, so shifting it smears the note: a 41 Hz E1 shifted up 20 Hz is no longer
heard as E1. This ADR decides how the shifter stays usable on bass and what it leaves out.

## Decision

- **A split at a crossover, the lows pass dry.** A fourth-order Linkwitz-Riley pair (two second-order Butterworth sections each for the low-pass and the high-pass, `src/shifter.rs`) splits the input. The lows are summed back unshifted; only the highs are shifted. The two bands of a Linkwitz-Riley pair sum to an all-pass, not to the input, so the output at mix 1 is the lows plus the shifted highs, and mix 0 is the input bit for bit. The default crossover is 150 Hz, the range 60 to 400 Hz. Below 60 Hz the lows always stay dry, so the note's fundamental and its low partials never move.
- **The highs go through the Hilbert shifter of Open Ring Modulator (ADR 0003 there), unchanged.** The
  IIR all-pass network is 90° apart from about 40 Hz up, and the crossover keeps the shifted band above
  the range where it drifts. `src/hilbert.rs` is a copy of that file. A fix goes to both.
- **Shift range: ±500 Hz coarse, ±10 Hz fine.** Bass partials sit between 40 Hz and a few kHz. A shift
  of more than a few hundred Hz moves the highs well out of the band that the note's character lives in,
  so the range is kept to what a bass player uses, and the fine control trims detuning.
- **Mix and output.** Mix 0 is the input bit for bit (the wet part is never added), and the output is a
  gain in dB, as in Open Ring Modulator.
- **No latency.** The LR4 split and the all-pass Hilbert network need no lookahead, so the plugin reports
  zero latency, from `activate()`.
- **Stereo and mono.** Each channel has its own split and Hilbert pair and shifts by the same Hz. This
  skeleton doesn't do the stereo spread Open Ring Modulator has.

## Considered options

- **Shift the full band.** Simpler, and it's what the ring modulator's shift mode does. But on bass the
  fundamental moves with everything else, and the note loses its pitch. Rejected for the bass use.
- **An FFT-based shifter.** Precise down to the bottom, but it reports latency (the frame length) and
  smears transients. Rejected, as in ADR 0003 of Open Ring Modulator.
- **A shifter with a crossover inside Open Bass Pedalboard instead of a standalone plugin.** The pedalboard
  already has a bass chain with a crossover in its Splitter (ADR 0019 there). A standalone plugin matches
  the rest of the backlog, one repo per effect, and it can be used on its own. Whether it also goes into the
  pedalboard's effect list is a later decision, which would need its own ADR there.

## Consequences

- With a shift of 0 and mix 1, the output is the Linkwitz-Riley sum: the lows plus an all-passed copy of the highs. The highs keep
  their level and spectrum but get a different phase, which colours the sound like a phaser, as ADR 0003
  says of the Hilbert network. This is expected, and it's why mix 0 is the only exact bypass.
- Between the crossover and about 60 Hz, the Hilbert network's accuracy is the limit. A crossover at 60 Hz
  pushes the shifted band down to where the quadrature drifts, so the default 150 Hz is the safe setting.
- The shift is applied only above the crossover, so the lows and the shifted highs no longer line up
  harmonically. That's the effect, not a fault.
- The skeleton has no editor yet, so the plugin shows the host's generic controls.

## Plan

1. This skeleton: the engine, the parameters, the plugin for VST3 and CLAP, and the tests (mix 0 exact, the
   highs move by the same Hz with the image 35 dB down, the lows stay dry, no NaNs at the extremes, no
   allocation in `process`). It builds and runs `cargo test --lib`.
2. An editor in egui, the way Open Ring Modulator's is: a simple view with shift, mix, crossover and output,
   and an advanced view with fine shift and output. A live spectrum showing the split.
3. Factory presets and the user presets (copied unchanged from the other Hamelatoire plugins).
4. The CI build, the installers, the Audio Unit through clap-wrapper and the website, as the other plugins.
5. Listen on a real bass before a release: the tests check the frequencies and the level, not the sound.
