---
status: accepted (built)
---

# Zero-latency partitioned convolution, up to ten seconds

A reverb can be played through live, so the plugin should add no latency, and a cathedral at 96 kHz has to fit in a small share of one core, in every buffer and not only on average. `crates/convolution` splits the response into parts, each with its own way to convolve it. `B` is 128 samples at 44.1 and 48 kHz, and doubles with each doubling of the rate (`engine::block_for`):

| Part of the response | At 48 kHz | How |
| --- | --- | --- |
| `0` to `B` | the first 2.7 ms | Directly, one sample at a time, in sixteen running sums so the compiler can use vectors |
| `B` to `16 B` | to 43 ms | Partitions of `B`, uniform overlap-save, all at once every `B` samples |
| `16 B` to `128 B` | to 0.34 s | Partitions of `8 B`, work spread out |
| `128 B` on | to 10 s | Partitions of `64 B`, work spread out |

- **Partitions of `B`:** every `B` input samples, one forward FFT goes into a frequency-domain delay line, each partition's spectrum multiplies the input spectrum from that many blocks ago, and one inverse FFT gives the next `B` samples. The part starts `B` samples in, so that one block of delay is exactly what it needs.
- **Larger partitions** (`src/spread.rs`): a block of input is worked on while the next one fills, and played while the one after does. That takes two blocks, so each size starts two of its own partitions into the response, and the sum still has no latency.
- **The work is spread evenly.** Four times every `B` samples, each size does its share of a block's work, in small pieces with a known cost. The large FFTs are cut up too, as a matrix of small ones, so there's no single step that's slow. A size is only used when there's more than three partitions for it, where it's worth its FFTs. Otherwise the size before it goes on to the end: at 48 kHz, the largest is used from 0.85 s, and a response under 0.11 s uses none.

**Length goes up to 10 s,** and that's permanent from the first release. Concert halls ring for two to three seconds and cathedrals for five to ten, so it holds nearly every space people record. What a longer limit costs is memory and loading time, more than CPU: a ten-second stereo response takes about 16 MB at 48 kHz and 62 MB at 192 kHz, and twice that while it crossfades.

A stereo response, on one core of an Apple silicon Mac with other builds running, as a share of real time (`cpu_use_on_average_and_in_the_worst_buffer`, an ignored test that keeps each buffer's quickest of 12 runs):

| Rate, length | Average, before | Average, now | Worst 16-sample buffer, before | Worst 16-sample buffer, now |
| --- | --- | --- | --- | --- |
| 48 kHz, 0.05 s | 0.7% | 0.25% | 1.4% | 1.2% |
| 48 kHz, 0.5 s | 1.3% | 0.4% | 6.8% | 1.4% |
| 48 kHz, 2 s | 3.6% | 0.5% | 25% | 1.7% |
| 48 kHz, 10 s | 16.5% | 0.8% | 133% | 2.3% |
| 96 kHz, 2 s | 9.3% | 1.2% | 109% | 7.3% |
| 96 kHz, 10 s | 33% | 1.8% | 497% | 9.6% |

## Considered Options

- **Plain FFT overlap-add with one large block:** simple and the cheapest per sample, but its latency is the whole block, which is too much for a musician playing through it.
- **Partitions of `B` for the whole response,** as it was: its work grows with the length, all in one buffer in every `B` samples. Ten seconds doesn't fit in a 16-sample buffer.
- **A worker thread for the large partitions:** the audio thread would have to wait for it when it's late, or leave a hole in the sound, and an offline render is always ahead of it.
- **Whole FFTs, one per slice of time:** simpler, but one of 16,384 samples in a 16-sample buffer is the kind of spike this is meant to avoid.
- **A maximum of 20 or 30 s:** the audio thread could do it, but memory and loading time double or triple for a few rare spaces, and Length would be harder to set.

## Consequences

- The partitions of `B` still do their FFTs in one buffer of every `B` samples, which is what's left of the worst case. There are at most 15 of them once the larger sizes are in use.
- A reset doesn't clear the input spectra. It only marks them as silent, so its cost doesn't grow much with the length.
- Open IR Loader, Open NAM Player and Open Bass Pedalboard use the same crate, and gain the lower CPU use from 0.11 s on. Only the rounding differs there: the tests hold the error against direct convolution to 114 dB below the peak.
- A response longer than Length is cut there, with a short fade ([ADR 0004](0004-loading-off-the-audio-thread.md)).
- `matches_direct_convolution`, `long_responses_match_direct_convolution`, `every_partition_size_keeps_its_place`, `unit_impulse_passes_the_input_through` and `a_delayed_impulse_delays_the_input` check the convolver against direct convolution, for lengths around every place where a size starts. A change to the partitioning must keep them passing.
