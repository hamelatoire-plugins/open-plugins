---
status: accepted (built)
---

# Saturation uses Open Saturator's tape curve, oversampled

This is the default of three kinds of distortion. [ADR 0021](0021-more-kinds-of-distortion.md) has the other two.

Saturate pushes the signal into Open Saturator's tape curve, `x / √(1 + x²)`, the gentlest of its curves, which starts compressing early and never quite flattens. The output is divided by the geometric mean of the curve's small-signal gain and its full-scale gain at the drive, so more drive thickens the sound without much change in level. The amount blends the shaped signal with the clean one inside the oversampler, so they stay in phase.

The curve adds harmonics above the host's Nyquist frequency, which would fold back down as aliasing. Saturate runs at 2x (the default) or 4x with Open Saturator's half-band FIR oversampler, or not at all. The oversampler is linear-phase, so its latency is exact and goes into the chain's ([ADR 0003](0003-module-chain-and-fixed-latency.md)). Only Saturate is oversampled: the other modules are linear, or alias on purpose (Degrade).

## Consequences

- **Both channels go through the oversampler side by side** (`Frame` in `oversampling.rs`), so the compiler can do two at a time. This is the one change from Open Saturator's. The taps are still added in the same order, since another order rounds differently, so the output is the same, bit for bit.
- Changing the oversampling changes the latency and clears the oversampler's filters, which clicks. CLAP hosts are asked for a restart, since only `activate` may report a new latency there (`latency_changed`, `a_latency_change_while_processing_restarts_a_clap_host`). It's a setup choice, not something to automate.
- With Saturate off its bypass is a pure delay of the oversampler's latency, so switching it doesn't shift the signal in time.
