---
status: proposed
---

# 0001: Bass vocoder design

Not built on `main` yet; the skeleton only passes the input through with its output gain.

## Context

A vocoder imposes the spectral envelope of one signal (the modulator: here the bass) on another (the carrier), so a sustained carrier speaks with the bass's syllables. The usual result is thin on the bottom: the carrier's fundamental sits in the bands the modulator rarely fills, and a low note on the bass often has no band to carry it. The pedalboard's rule applies here too: every effect is voiced for bass, keeps the low end solid and tracks down to 25 Hz.

## Decision

**Carrier.** An internal, band-limited sawtooth (polyBLEP, as in Open Ring Modulator, ADR 0004), with a noise option and a mix of the two, at a pitch the user sets from 40 Hz to 400 Hz (default 110 Hz). Pitch tracking of the input is deferred to a later ADR, which would reuse the tuner's pitch detector (the pedalboard's ADR 0030 and its tuner, `src/pitch.rs`).

**Modulator filterbank.** 16 bandpass state-variable filters, log-spaced from 100 Hz to 8 kHz (about 0.4 octave apart), one bank per channel. Each band's envelope is the rectified band through a one-pole attack and release (attack 1 to 50 ms, default 5 ms; release 5 to 500 ms, default 40 ms). The carrier runs through the same bank and each band is multiplied by its envelope; the bands are summed.

**Keeping the lows.** The vocoded signal is high-passed at a clean-lows crossover (80 to 250 Hz, default 150 Hz, Linkwitz-Riley 4th order), and the input's content below the crossover is added back unchanged, so a bass note's fundamental is never replaced by the carrier and the low end is never thinned. The lowest band starts at 100 Hz, so the bank doesn't need to reach 25 Hz; the input's lows cover that.

**Mix.** `out = (1 - mix) * input + mix * wet`, with output gain after. At mix 0 the output is the input bit for bit (the same rule as the other pedals, ADR 0003 in the pedalboard).

**Latency.** None. The filters and followers are causal with no lookahead, and nothing in the path needs a delay. Nothing here adds latency, so nothing is reported.

**Real-time.** The banks and buffers are built in `initialize()`. `process` allocates nothing and never locks; `assert_process_allocs` stays on.

**Parameters.** `mix`, `output`, `carrier-wave` (saw, noise, saw and noise), `carrier-pitch`, `attack`, `release`, `clean-lows`. Their ids are permanent once a version is released, so they're chosen now and not renamed later.

## Alternatives turned down

- **External sidechain (a second input).** Common in hosts, but many bass rigs have one stereo bus, and it needs a routing step the user must get right. Deferred; a later ADR can add an optional aux input.
- **FFT vocoder.** Smoother bands, but it adds a block of latency, which the rest of the pedalboard avoids (ADR 0021 in the pedalboard holds latency to what must have it).
- **Full-range vocoder with no clean lows.** The usual sound, but it loses the fundamental on bass, which the project rules against.

## Tests planned

- Mix 0 is bit-transparent; output gain 0 dB with mix 1 keeps a 40 Hz sine's level within 1 dB.
- No latency reported; a click on the input shows no delay.
- Carrier at 110 Hz with a bass sine modulating: energy above the crossover follows the modulator's band envelope; energy below it equals the input's.
- No NaNs or denormals at extreme settings; `processing_never_allocates`.

## Consequences

- The clean-lows blend is a fixed crossover, so the vocoded voice is not heard below 150 Hz at the default. That is intended: it is the price of a solid bottom.
- The filterbank and envelopes are new DSP with no sibling to copy; they go in `src/vocoder.rs` once built.
