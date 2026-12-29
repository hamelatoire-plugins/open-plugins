---
status: accepted (built)
---

# 2x oversampling, with a constant latency of 3 samples

The clipper runs at twice the sample rate, through the same half-band filter and antiderivative anti-aliasing as Open Bass Pedalboard's overdrive (its ADR 0053). The filter is in `crates/pedal-blocks`, and both plugins use it.

Its round trip takes 3 samples (0.06 ms at 48 kHz). The plugin always reports them, from `activate`, and the clean bass is delayed by the same 3 samples. So is the whole sound while **On** is off: the bypass is bit-exact, 3 samples late, and the host lines it up.

## Considered Options

- **No latency while the drive is off.** Switching it would then change the latency, which CLAP only allows in `activate`, so the host would have to restart the plugin.
- **Not reporting the 3 samples,** as the pedalboard does with its overdrive (its ADR 0078). On its own track, the drive would then sit 3 samples late against a parallel clean one.
- **A quality switch.** It costs little to run all the time, and one more control isn't worth it.

## Consequences

- Hard-driven high notes have much less inharmonic grit. Tests measure it against the bare clipper.
- The gain, the bias and the tone stack are unchanged. How the top end sounds still needs a listening check on a real bass.
