---
status: proposed
---

# Dynamic EQ: one dynamic band, then more

## Context

A dynamic EQ is a bell (or shelf) whose gain follows the level in its own frequency range: it cuts a resonance only when it pokes out, or lifts a thin band only when it falls away. For bass it covers jobs that a fixed EQ and a full-band compressor can't: taming the boom at 60 Hz on loud notes without thinning the note, or lifting the 800 Hz "clank" only on a quiet pluck.

The board's Graphic EQ is fixed; the de-esser (Open De-Esser) is a dynamic cut that's tuned to sibling sounds. This plugin generalises that: any band, either direction.

## Decision

A plugin with one dynamic band in this first version (`src/dyneq.rs`), and more bands once the one band is right on a real bass.

**The band.** A topology-preserving-transform state-variable filter (Zavalishin). Its bandpass output has unity gain at the centre, so the bell is

    y = x + (G − 1) · bp(x)

With G = 1 the bell is exactly the input: `a_band_that_never_acts_is_bit_exact` checks it. G is the band's gain in linear terms, set per frame by the detector. The bell's centre gain is exactly G and its skirts fall away with the bandpass, which keeps the Q's meaning.

**The detector.** The detector reads the band's own bandpass output `bp(x)`, so it measures what the bell acts on. It squares it, smooths it with a 10 ms one-pole (the mean-square power), and takes the louder channel. The level is `10·log10(power)` in dB, so a sine reads at its RMS level in its band.

**The gain computer.** Downward (Cut): above the threshold, the target is `−min(range, over · (1 − 1/ratio))`. Upward (Boost): below the threshold, `+min(range, under · (1 − 1/ratio))`. This is the same soft-ratio rule the compressor uses, applied to one band; a 1:1 ratio never moves, and the range caps the move.

**Smoothing.** The gain in dB moves toward the target with an attack when it grows in magnitude and a release when it shrinks.

**Stereo.** Both channels share one gain (the louder channel's detection), so the image doesn't shift.

## Bass

- **Frequency range: 25 Hz to 12 kHz.** The lowest band is 25 Hz, so a dynamic cut can sit on the low E's fundamental and below (AGENTS.md: track down to 25 Hz).
- **The detector at 25 Hz.** A 25 Hz band's power ripples at 50 Hz. A 10 ms follower attenuates that ripple to a few per cent, so the gain doesn't wobble with each cycle. The filter's transient takes a few cycles to settle at 25 Hz; the test allows for it by measuring after 3 s.
- **Precision.** The filter's coefficients are `f32` here. At 25 Hz, `g ≈ 0.0016`, which is well within `f32`'s precision. If a sub band shows stepping in a spectrum check, move the state to `f64`. That's an open question below, not a decision.
- **No latency.** The band adds none, so the plugin reports none, and the host's delay compensation stays untouched.

## Real-time safety

`process` allocates nothing and locks nothing: the coefficients are computed in `set`, called once per block from `process` (a `tan` and a few multiplies), and the per-sample work is a fixed number of multiplies and one `10^x` and one `log10`. The `assert_process_allocs` feature in nice-plug catches any allocation in a debug build.

## Consequences

- Changing `freq` or `q` in a block jumps the filter's coefficients rather than gliding. A click is possible on a fast sweep at high Q. The fix is to interpolate the coefficients per block (planned with the editor).
- The detector ignores the bell's own gain: the detection is on `bp(x)` of the input, so there's no feedback loop from G to the level, and the gain can't oscillate by itself.
- The editor's display (the bell and the moving gain) isn't built yet. AGENTS.md's rule: check the editor in a host or the standalone, since the tests only cover the DSP.

## Not yet decided (open questions)

1. **Bands.** One band first; then how many, and whether a band's controls are shown on a row like the parametric EQ's.
2. **Shelves and a sidechain.** A dynamic shelf (low or high) and an external sidechain input. Both are common; neither is in version 1.
3. **Coefficient smoothing** (above).
4. **Mid/side or per-channel detection.** Linked detection is the default. Per-channel detection is a switch for later.
5. **Look-ahead.** Would add latency, so it waits until the rule about latency (AGENTS.md) is settled for this plugin.

## Alternatives considered

- **A multiband compressor with a bell shape.** Closer to a crossover than a bell; a bell's skirts are what a bass player expects.
- **A fixed EQ with a sidechain compressor on the band.** Two plugins' worth of controls for one job, and the sidechain isn't in version 1.
- **An FFT-based dynamic EQ.** Would give exact bell shapes and per-bin dynamics, but adds latency and a block of detection delay that a bass player hears as lag.
