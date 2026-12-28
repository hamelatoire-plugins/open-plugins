---
status: proposed
---

# 0001: Tape stop design

Builds the engine and tests in `src/tape.rs`; the editor is not built yet.

## Context

The backlog item "New plugin: Tape stop" asks for the sound of a tape transport being braked to
a halt, with the pitch falling as it slows, and spun back up. It is to be built as a standalone
plugin in the `open-*` pattern, voiced for bass: the low end must stay solid and the effect must
track down to 25 Hz, as in the pedalboard's rules (`open-bass-pedalboard/AGENTS.md`).

## Decision

A stereo delay line whose **read head** runs at a variable speed while the **write head** always
records the live input at the sample rate.

- **Running** (footswitch off, at rest): speed is exactly 1, the read head sits on the live
  sample, and the output is the input bit for bit. No latency.
- **Stop** (footswitch on): the transport's phase slews from 0 to 1 over the stop time. Speed is
  `1 - phase ^ (1 + 2 * curve)`, so 0 is a linear brake and 1 holds the speed up and then
  drops it. The read head falls behind the write head, which is the pitch falling (a half
  speed is an octave down). At speed 0.05 or below the output fades to silence and the head is
  put back on the live sample, so the tape cannot lag further than the stop time.
- **Spin-up** (footswitch off after a stop): phase slews back to 0 over the spin-up time, and
  while it does a proportional pull (`4 / spin time` per sample times the lag) brings the read
  head back to the live sample, so the tape catches the input up instead of staying delayed.
  Once the lag is under 0.05 samples, it snaps to zero and the bypass is bit exact again.

Interpolation is four-point Lagrange over samples already recorded, so the read never looks
ahead of the write head and a zero lag reads the sample directly. The result is zero latency.

## Parameters

| Control | Range | Default | Notes |
| --- | --- | --- | --- |
| Stop | on/off | off | the footswitch |
| Stop time | 0.2 to 4 s | 1.5 s | how long the transport takes to halt |
| Curve | 0 to 1 | 0.3 | linear brake to a heavy reel |
| Spin-up time | 0.1 to 2 s | 0.6 s | how fast it spins back up |
| Output | -24 to +12 dB | 0 dB | 0 dB is exact unity |

## Bass considerations

- At 55 Hz the pitch passes through 27 Hz at speed 0.5 and 14 Hz at 0.25, so the lows fall out of
  hearing at the end of a stop. That is the effect, not a bug, but the stop time's default is
  set so most of a note is still audible while it falls.
- The read is linear in the tape speed, so a low note keeps its waveform shape through a stop
  (no low-end comb from a modulated comb filter).
- Linear interpolation dulls the highs at fractional positions; Lagrange at four points keeps the
  bass flat. The highs are a tape-like softening, not a problem to remove.

## Alternatives considered

- **Resampling the block** (time-stretch the buffer by a varying ratio): needs look-ahead, so
  it adds latency, which the pedalboard's rules forbid.
- **Freezing the last note and pitch-dropping it**: simpler, but it ignores the input while it
  stops. The tape should keep recording, as a real one does, so a spin-up returns to the live
  sound.
- **A fixed read delay with a moving pitch**: that is a pitch shifter, not a transport.

## Consequences

- The buffer is 4.5 s per channel, allocated in `activate`. The rules that the pedalboard keeps
  (no allocation in `process`, no lock on the audio thread) hold here too.
- Stop and spin-up slew, so a footswitch press never clicks.
- A stop reports zero latency to the host, so the footswitch never changes the latency.

## Not done yet

- The editor: a single stompbox with the footswitch, the stop time, curve, spin-up time and
  output knobs, and a plot of the speed curve (the same helper that draws the phase).
- Listening tests on a real bass, which the tests cannot make (see the pedalboard's AGENTS.md).
- The tests in `src/tape.rs` check silence, bit-exact bypass, pitch falling and a non-finite input;
  they do not check how the stop sounds.
