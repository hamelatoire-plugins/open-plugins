---
status: accepted (built)
---

# Zero-latency partitioned convolution

A cabinet impulse response is played live, so the plugin should add no latency, and a two-second reverb response at 96 kHz has to fit in a small share of one core. `crates/convolution` splits the response at one partition of `B` samples:

- **The head, `h[0..B]`, is convolved directly**, one sample at a time. That's `B` multiplies per sample, cheap for `B` = 128. They go into sixteen running sums, not one, so the compiler can use vectors.
- **The tail, `h[B..]`, uses uniform partitioned overlap-save** with FFTs of `2B`: every `B` input samples, one forward FFT goes into a frequency-domain delay line, each partition's spectrum multiplies the input spectrum from that many blocks ago, and one inverse FFT gives the tail's next `B` samples. Since the tail starts `B` samples into the response, that one block of delay is exactly what it needs.

The sum has no latency, so the plugin reports none. `B` is 128 at 44.1 and 48 kHz and doubles with each doubling of the rate (`engine::block_for`), which keeps the tail's cost per second about the same. The FFTs come from realfft (on rustfft), with the inverse transform's scale folded into the stored spectra.

In a response longer than 0.11 s (at 48 kHz), the far end of a response is in larger partitions, with their work spread out. They were added for Open Convolution Reverb, whose [ADR 0003](../../../open-convolution-reverb/docs/adr/0003-zero-latency-partitioned-convolution.md) describes them. Shorter responses, which most cabinets are, have none. At 48 kHz in a release build, a stereo response of 0.05 s takes about 0.25% of one core and one of two seconds 0.5%, with 1.7% in its worst 16-sample buffer (`cpu_use_on_average_and_in_the_worst_buffer`, an ignored test).

## Considered Options

- **Plain FFT overlap-add with one large block:** simple and the cheapest per sample, but its latency is the whole block, which is too much for a guitarist playing through it.
- **Uniform partitions with a latency of `B`, no direct head:** simpler, but 2.7 ms of latency for nothing when the head costs so little.
- **Non-uniform partitions (small blocks first, then larger ones):** cheaper for long reverbs, but the large blocks need their work spread over several callbacks, or a worker thread, to avoid a spike. Not worth it for this plugin's short responses alone. Built later, for a reverb.

## Consequences

- The FFT work happens once every `B` samples, so CPU use per host buffer is uneven when the buffer is smaller than `B`. The larger partitions' work is spread evenly.
- Responses are capped at two seconds after Start ([ADR 0004](0004-loading-off-the-audio-thread.md)). Its range is permanent, and longer reverbs are for Open Convolution Reverb.
- `matches_direct_convolution`, `unit_impulse_passes_the_input_through` and `a_delayed_impulse_delays_the_input` check the convolver against direct convolution for responses shorter than, equal to and longer than a partition. A change to the partitioning must keep them passing.
