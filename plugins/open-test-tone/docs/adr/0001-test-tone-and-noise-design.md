---
status: proposed
---

# 0001. Test-tone and noise generator: design

## Context

The backlog item "New plugin: Test-tone and noise generator" asks for a tool, not an effect.
Its use is to check a chain: a sine to hear a pitch tracker, a sweep to find resonances and
aliasing, noise to see how a gate, EQ or compressor responds. The bass pedalboard
(open-bass-pedalboard) is voiced for bass, so the tool should reach 25 Hz for the low end and
20 kHz for the top, as the pedalboard's effects do.

## Decision

A standalone plugin (VST3, CLAP and AU, through clap-wrapper as in ADR 0012 of the sibling
repositories) with one generator, four sources and two modes.

- **Sources:** Sine (pitch from 20 Hz to 20 kHz), Sweep (logarithmic, 20 Hz to 20 kHz, each
  octave the same time, restarting after the chosen sweep time from 0.5 s to 60 s), White
  noise (uniform, as a generator of the simplest spectrum) and Pink noise (Paul Kellet's
  economy filter, about -3 dB per octave).
- **Modes:** Replace (the generator is the output, a test source on its own) and Add (the
  generator is summed with the input, for a tone or a noise bed on top of a bass).
- **Level** in dB below full scale, default -18 dB, so a default run is not loud.
- **On/off** with a bit-exact bypass when off: the buffer is not touched, as in the pedalboard
  (ADR 0003 there). Switching fades over 10 ms.

## Consequences

- No latency, and none reported. The generator is a pure source, so no footswitch changes
  the latency.
- No allocation or lock in `process`; the generator's state is set up in `activate()`.
- Sine and sweep frequencies are clamped to 20 Hz to 20 kHz, below Nyquist at 44.1 kHz, so
  a value typed above 20 kHz does not alias.
- Noise uses an xorshift generator: deterministic, so a test reproduces, and not
  cryptographic, which doesn't matter here.

## Open questions for the user

1. **Pink noise filter:** Kellet's economy filter is roughly -3 dB per octave, not exact. Is
   that accurate enough for a test source, or does the user want a 7-pole filter for a
   tighter slope?
2. **Editor:** the skeleton has no window. The first editor should show the level meter of
   the generator output and the chosen source's frequency, not a full spectrum; a spectrum
   belongs in open-spectrum-analyzer. Is that the right split?
3. **Sweep direction and shape:** only a rising logarithmic sweep is planned. Is a falling
   sweep or a linear sweep needed?
4. **Stereo:** both channels get the same signal. A decorrelated noise option for stereo
   tests (for open-stereo-scope) would need a second generator state. Wanted?

## Plan

1. This skeleton: the generator DSP with tests, and the nice-plug plugin with its parameters
   and no editor. The build tooling (xtask, bundler.toml, COPYING) comes from open-bitcrusher.
2. Second PR: the CI workflow, the installers, the AU build and the release labels, copied
   from open-bitcrusher and renamed.
3. Third PR: the editor, checked at 900 x 600 in a host and the standalone.
4. Listen on a real bass and a speaker before release: the tests check levels, pitch and
   stability, not how the noise sounds.
