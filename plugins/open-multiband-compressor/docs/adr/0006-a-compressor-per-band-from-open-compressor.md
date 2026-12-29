---
status: accepted (built)
---

# Each band's compressor is Open Compressor's

Each band has its own feed-forward compressor built from Open Compressor's blocks (`crates/dynamics`, and an `envelope.rs` of its own in `src/dynamics/`): a peak or RMS level detector, the stereo link, the soft-knee gain computer and the attack/release envelope smoothing the gain reduction in dB. The detector reads the band itself, after the input gain. Detection and stereo link are global, the curve, times and makeup per band.

Open Compressor's auto makeup, sidechain and lookahead are left out, as was auto release until ADR 0016: each would be per band, tripling the controls for little gain, and lookahead would add latency where the crossover has none.

## Consequences

- The curve the editor draws and the one applied are the same `GainComputer`, tested against the published formula.
- The detector and gain computer are shared, so a change to them reaches this plugin too. A fix to `envelope.rs` in Open Compressor should be copied here, and the other way round.
