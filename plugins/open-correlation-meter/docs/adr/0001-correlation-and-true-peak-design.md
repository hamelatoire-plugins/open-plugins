---
status: accepted (built)
---

# A stereo correlation and true-peak meter

Mixing a bass needs two readings: how alike the left and right channels are (a stereo bass can collapse or cancel out on a mono PA), and how high the peaks go between samples. Open Loudness Meter and Open Stereo Scope each show one of them among much else. This plugin shows both, and nothing else.

1. **Correlation is the normalised cross-correlation of L and R, smoothed by a 300 ms one-pole:** +1 is mono, 0 unrelated, −1 cancelled in mono. The level doesn't change it. `src/correlation.rs` checks it against sines a known angle apart, which read the cosine of that angle.
2. **Silence reads 0, and the window says "No signal".** Both means fade together when a signal stops, so their ratio would hold its last value for over a minute. Once both channels have been under −80 dBFS for 300 ms, the means are cleared. One silent channel reads 0 too, as there's nothing to compare the other with.
3. **True peak is Open Loudness Meter's detector:** the 4x oversampling of BS.1770-4 annex 2, and 2x from 192 kHz. `src/true_peak.rs` checks it against EBU Tech 3341's cases 15 to 19, within the +0.2 and −0.4 dB it allows. The code is copied, as Open Limiter's is, so a fix goes in all three.
4. **The highest true peak stays until the user resets it.** The host stopping, restarting or changing the sample rate keeps it, so it can be read after the song. Peaks above −1 dBTP, EBU R128's ceiling, turn red and are named.
5. **It measures all the time,** also with the window closed, so the highest peak covers the whole song.
6. **The audio passes through untouched, stereo in and stereo out.** A mono source on a stereo track reads +1.
7. **No parameters.** Resetting the peaks is a button and not a parameter: a parameter's ID is permanent, and there's nothing to automate.

## Considered Options

- **A shared crate for true peak:** right by the root's ADR 0005, but it changes two released plugins, so it's a pull request of its own.
- **A sliding window for the correlation:** it forgets a stopped signal by itself, but needs a buffer that depends on the sample rate, and reads less steadily.
- **Clear the highest peak when the host resets the plugin,** as Open Loudness Meter does: some hosts reset on stop, just when you want to read it.

## Consequences

- With no parameters, clap-validator's `param-conversions` divides by zero until CI has a validator with the fix (`AGENTS.md`).
- The highest peak isn't saved with the project.
