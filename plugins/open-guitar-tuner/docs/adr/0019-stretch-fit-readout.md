---
status: accepted
---

# The cents readout comes from a stretch fit, so a stiff string doesn't read sharp

A stiff bass string's upper partials are stretched sharp, and the fast tracker locks onto that spacing, so it reads the note sharp: about 2.4 cents per 1e-4 of stiffness in Open Bass Pedalboard's measurements (its ADR 0049, from synthetic signals). This adopts that research's stretch fit (its option S) for the tuner's readout. The measurements there are synthetic; the stiffness values are an assumption until a real string is tested.

## Decision

- **Fast needle unchanged.** The analyzer and the pitch detector (`crates/pitch-detect`, shared with Open Bass Pedalboard) are not changed, so the needle still moves on the shipped tracker.
- **Stretch fit beside them.** `StretchFit` in `crates/pitch-detect`, shared with Open Bass Pedalboard and Open Pitch to MIDI, averages the input down to about 12 kHz, takes the last 0.4 s, Hann-windowed and zero-padded four times, finds each partial near `k` times the fast reading, refines it by parabolic interpolation, and fits `(f_k / k)^2 = f0^2 (1 + B k^2)` by least squares. All buffers are made in `new`, so it allocates nothing on the audio thread.
- **When it runs.** `src/measure.rs` runs it only after the fast note has held for 0.4 s (24 analyses), then twice a second. It starts again on a new note (more than a semitone away) and when the note stops. The cents it reads are shown to a tenth of a cent, as `--` until it has settled.
- **Colour bands.** Green within ±0.5 cent, amber within ±5, red beyond (were 2 and 15). They colour the needle, the note and the readout.
- **Reference.** The A4 control is already a saved parameter (`reference`, 415 to 466 Hz), and the readout uses it, so no parameter is added. The pedalboard's 430 to 450 Hz range is not adopted: it would narrow a range players already use.
- **Cost.** 71 µs per estimate in a release build on the build machine, at any sample rate and all in one buffer: 5% of the time a buffer of 64 samples has at 48 kHz. It was 297 µs before the averaging, and grew with the sample rate (`cargo test --release -p pitch-detect --lib stretch_fit_release_timing -- --ignored --nocapture`). The averaging moves the reading by 0.04 cents at most, measured on synthetic strings from 31 to 1,175 Hz.

## Consequences

- The readout changes for every player, and it is more exact than the needle. A green note now means within half a cent of the fit.
- The new bands are tighter, so a note the fast needle shows as near-true may read amber.
- `tuner-mic`, the desktop app, still draws the older readout and bands. It is a separate follow-up.
- Stiffness is not measured on real strings. Checking a real low string against a reference tuner is the test that settles whether the readout matters.
- Noise at lower signal levels is tested only for a note at a tenth of the level with the same noise.
