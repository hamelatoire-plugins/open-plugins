---
status: accepted (built)
---

# 0001: Bass vocoder design

The engine is `src/vocoder.rs`, with its filters in `src/vocoder/bank.rs` and its carrier in `src/vocoder/carrier.rs`. It hasn't been heard on a real bass yet.

## Context

A vocoder imposes the spectral envelope of one signal (the modulator: here the plugin's input, a bass or a voice) on another (the carrier), so a sustained carrier speaks with the bass's syllables. The usual result is thin on the bottom: the carrier's fundamental sits in the bands the modulator rarely fills, and a low note on the bass often has no band to carry it. The pedalboard's rule applies here too: every effect is voiced for bass, keeps the low end solid and tracks down to 25 Hz.

## Decision

**Nothing to connect.** The input is the modulator and the carrier is built in, so there is no sidechain input and no MIDI: the plugin works as soon as it's on a track. With a silent input every band closes, and the output is exact silence rather than a held carrier.

**Carrier.** An internal, band-limited sawtooth (polyBLEP, as in Open Ring Modulator, ADR 0004), with a noise option and a mix of the two, at a pitch the user sets from 40 Hz to 400 Hz (default 110 Hz). Pitch has no effect on the noise. Both channels share one carrier, so the vocoded sound is as wide as the input's levels make it. A change of wave fades over 20 ms.

**The carrier's bands are level.** A saw loses 6 dB per octave, and white noise gains 3 dB in each octave's band. Left alone, the carrier's own balance would be added to the input's: dull with the saw, sharp with the noise. So each band of the carrier is brought to the same level first, from its known spectrum and not by measuring it. The output then has the input's balance and about its loudness, at any pitch and with either wave (`the_vocoded_sound_is_as_loud_as_what_it_replaces`).

Pitch tracking of the input is deferred to a later ADR, which would reuse the tuner's pitch detector (the pedalboard's ADR 0030 and its tuner, `src/pitch.rs`).

**Modulator filterbank.** 16 bandpass state-variable filters, log-spaced from 100 Hz to 8 kHz (about 0.4 octave apart), one bank per channel. Each band is two filters in series, down by 3 dB halfway to the next: a single one is so wide that every band hears the whole input, and vowels blur. Every other band is upside down, because neighbours are more than a quarter cycle apart where they meet and would cancel there. What's above the top band, such as the hiss of an S, comes through only as far as that band hears it. Each band's envelope is the rectified band through a one-pole attack and release (attack 1 to 50 ms, default 5 ms; release 5 to 500 ms, default 40 ms). The carrier runs through the same bank and each band is multiplied by its envelope; the bands are summed.

**Keeping the lows.** The vocoded signal is high-passed at a clean-lows crossover (80 to 250 Hz, default 150 Hz, Linkwitz-Riley 4th order), and the input's content below the crossover is added back unchanged, so a bass note's fundamental is never replaced by the carrier and the low end is never thinned. The lowest band starts at 100 Hz, so the bank doesn't need to reach 25 Hz; the input's lows cover that.

**Mix.** Mix acts above the crossover only: `out = lows + (1 - mix) * highs + mix * vocoded`, with output gain after. The first design mixed the input itself with the wet sound, but the crossover turns its lows by up to half a cycle at the crossover frequency, so the two would have cancelled: at a mix of 67% nothing would be left at 150 Hz (`the_lows_stay_full_at_every_mix`). The crossover's two halves add up to a phase shift and not to the input, so at mix 0 the output fades over 20 ms to the input itself, bit for bit (the same rule as the other pedals, ADR 0003 in the pedalboard).

**Latency.** None. The filters and followers are causal with no lookahead, and nothing in the path needs a delay. Nothing here adds latency, so nothing is reported.

**Real-time.** The banks are built in `activate`. `process` allocates nothing and never locks; `assert_process_allocs` stays on.

**Parameters.** `mix`, `output`, `carrier-wave` (`saw`, `noise`, `saw-and-noise`), `carrier-pitch`, `attack`, `release`, `clean-lows`. Their ids are permanent once a version is released, so they're chosen now and not renamed later.

## Alternatives turned down

- **External sidechain (a second input).** Common in hosts, but many bass rigs have one stereo bus, and it needs a routing step the user must get right. Deferred; a later ADR can add an optional aux input.
- **FFT vocoder.** Smoother bands, but it adds a block of latency, which the rest of the pedalboard avoids (ADR 0021 in the pedalboard holds latency to what must have it).
- **Full-range vocoder with no clean lows.** The usual sound, but it loses the fundamental on bass, which the project rules against.

- **The carrier's own spectrum, left alone.** Simpler and closer to old hardware, but its balance is added to the input's, and the loudness changes with the pitch and the wave.

## Consequences

- The clean-lows blend is a fixed crossover, so the vocoded voice is not heard below 150 Hz at the default. That is intended: it is the price of a solid bottom.
- A carrier pitched above a band's width leaves some low bands with no harmonic in them, so at 400 Hz the saw has gaps that the input's sound falls into. Noise, or a lower pitch, fills them.
- There is no limiter: a saw's harmonics line up into peaks, which can pass full scale when the input is near it.
