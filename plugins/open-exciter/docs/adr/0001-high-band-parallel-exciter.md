---
status: proposed
---

# A harmonic exciter that works only above a crossover, mixed in parallel

## Context

The backlog item "New plugin: Exciter / harmonic enhancer" asks for a plugin that adds brightness
and presence to a bass without touching its low end. The pedalboard's rule is that every effect
is voiced for bass guitar, keeps the low end solid and tracks down to 25 Hz (AGENTS.md). Adding
harmonics to the whole signal would generate harmonics of the bass fundamental, which muddy the
low end and smear the note's pitch, so the exciter must not see the lows at all.

## Decision

- **Work only above a crossover.** A fourth-order (two cascaded Butterworth, Q 0.707) high-pass,
  set from 300 Hz to 6 kHz with 1.5 kHz as the default, feeds the shaper. Below the crossover
  nothing is generated, so the bass fundamental never reaches a nonlinearity.
- **Shaper:** `tanh(k (x + bias))`, minus its value at zero and divided by `k`, so silence stays
  silent and a small signal comes out at unity. `k` is the drive. A bias makes it lopsided and
  adds even harmonics; the default is zero (symmetric, odd harmonics only).
- **A second-order DC blocker at 20 Hz** after the shaper takes out the offset a lopsided
  shaper leaves.
- **Parallel mix:** `out = (dry + amount × excited) × output`. The dry signal is never filtered,
  so with amount at zero the output is bit-exact (apart from the output gain, which is unity at
  0 dB), and the lows pass through whatever the amount.
- **No oversampling in this version.** The shaper is driven only by content above the crossover,
  so most aliasing falls above the band the plugin is for; a 2x half-band stage (as in
  open-saturator, ADR 0004 there) is the next step if the top end sounds harsh on a real bass.
  Zero latency, as AGENTS.md asks for anything that isn't the pitch shifter or the NAM pedal.

## Consequences

- Latency is zero, and nothing is reported to the host.
- The exciter's controls are Crossover, Drive, Bias, Amount and Output. None changes latency.
- Tests check: bit-exact bypass at amount zero; the bass fundamental (41 Hz) adds less than
  −40 dB of energy at full drive; a 3 kHz tone gains energy at 6 kHz; non-finite input stays
  silent and finite.
- Not built yet: the editor, the presets, the pedalboard `Pedal` number, a listening test on a
  real bass (AGENTS.md asks for one before a pedal changes). The skeleton builds the plugin with
  no editor, so the host shows its generic controls.

## Alternatives considered

- **Full-band saturation with a high-pass after (the saturator's approach):** simpler, but it
  puts harmonics of the bass into the low mids. Rejected for the bass.
- **Multiband exciter with a separate low band:** more control, more latency or more phase
  work. Left for a later ADR if the single crossover isn't enough.
- **Band-split with a linear-phase FIR:** zero phase error at the cost of latency, which the
  pedalboard's rule forbids for a footswitch-free effect. Rejected.
