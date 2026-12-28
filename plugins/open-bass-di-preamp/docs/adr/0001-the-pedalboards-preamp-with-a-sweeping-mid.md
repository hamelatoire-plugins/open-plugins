---
status: accepted (built)
---

# The pedalboard's DI preamp, with a mid that sweeps

The sound is Open Bass Pedalboard's DI preamp pedal, from `crates/di-preamp`, which the two share. The design and its measurements are [the pedalboard's ADR 0055](../../../open-bass-pedalboard/docs/adr/0055-bass-di-preamp-pedal.md). At the same settings the plugin gives the pedal's output sample for sample (`it_sounds_exactly_like_the_pedalboards_preamp`), and its defaults are the pedal's but for the level.

The chain: a low cut (off, 90, 120 or 160 Hz), the drive (1 to 60 times), the clipper, a 25 Hz DC block, a 6 kHz low-pass that stands in for a cabinet, four tone bands, the level, then the clean bass blended back in. No latency.

- **Two voicings.** Tight is a symmetric `tanh`, which makes odd harmonics only. Valve is the same curve with a bias of 0.3, which adds even ones. The low cut is a control of its own and doesn't follow the voicing.
- **The mid sweeps from 250 Hz to 1.5 kHz,** where the pedal has a switch between 500 and 800 Hz. That is the range [the pedalboard's ADR 0076](../../../open-bass-pedalboard/docs/adr/0076-tone-preamp-with-a-sweepable-mid.md) tried. It keeps the pedal's width (Q 0.9), so 500 and 800 Hz sound like the pedal's two positions. The knob is logarithmic and moves in whole Hz.
- **Nothing clicks.** Knobs are smoothed over 30 ms and the bypass over 10 ms. The voicing and the low cut can only jump, so a second copy of the preamp takes the new choice and is faded in over 20 ms (`src/engine.rs`, `switches_and_the_bypass_fade_instead_of_clicking`).
- **The default level is −12 dB,** where the pedal's is 0. At 0 dB the other defaults come out about 12 dB louder than the test bass line, so a new instance would jump in volume and sound better than it is next to the bypass. The default can still change until the first release.
- **The level is part of a factory preset,** set so that each is within 1 dB of the test bass line it's given, measured above 100 Hz. Only the bypass stays put.

## Considered Options

- **ADR 0076's other ideas,** a bias and a low cut that follow the drive: its measurements showed that the low cut doesn't keep a low string clean, and two voicings to choose from are easier to hear than one that moves.
- **A switch for the mid, as on the pedal:** a pedal has little room. A window has enough for a knob.
- **A low cut that sweeps:** it would glide instead of jumping. The four choices are the pedal's, so its sounds carry over.
- **The pedal's default level, 0 dB:** a new instance would start exactly like the pedal, but 12 dB louder than its input and its own presets.

## Consequences

- A change to `crates/di-preamp` changes the pedalboard's sound too.
- Switching the voicing on the pedalboard can still click at high drive. The pedal sets everything with `DiPreamp::set`, which leaves the anti-aliasing on the old curve. It's kept so that moving the code changed nothing there.
- Nobody has judged the sound on a real bass yet, here or on the pedal: the bias, the low cut's default and the presets are first guesses.
