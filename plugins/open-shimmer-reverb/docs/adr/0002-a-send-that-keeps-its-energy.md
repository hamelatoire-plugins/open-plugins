---
status: accepted (built)
---

# The shimmer send returns a set share of the reverb's energy, and its grains line up

[ADR 0001](0001-shimmer-reverb-design.md) puts a pitch shifter in a loop around a reverb. This says how that loop stays stable, what the Shimmer percentage means, and how the shifter keeps a held note in tune. The code is `src/shimmer.rs` and `src/grain.rs`.

## Decision

- **The reverb is a 16-line feedback delay network,** lines of 23 to 97 ms mixed by a Hadamard matrix, behind four allpass diffusers a side. The line spread and the diffuser lengths are Open Reverb's. Each line loses 60 dB in the Decay time, and sound at 8 kHz in 0.6 of it. The lines wander by 0.25 ms so the tail doesn't ring on fixed notes. The delay line, the filters and the gains are the shared crate `crates/reverb-blocks`.
- **The shimmer is added to the reverb's input; the reverb's own tail is untouched.** So Decay stays the decay time of the note as played, whatever Shimmer is. Each round comes a little later and lasts a little longer than the one before it.
- **The send is scaled by the reverb's own power gain.** A long reverb is louder than its input, so a send of 90% of it would grow each round. The network keeps a share `k` of its energy each time round, and white noise comes out with `0.25 k / (1 - k)` of its power. The send is divided by the square root of that, so each round has the square of Shimmer of the last one's energy, at any Decay. All of them together are at most 7 dB louder than the first, at 90%.
- **Every round goes up, so none can feed itself.** Nothing is pitched past half the sample rate, where it would fold back down: a 48 dB per octave low-pass sits before the shifter, at 9 kHz for an octave and lower in proportion for the other intervals. Without it, sound at a third of the sample rate would fold onto itself and could ring for ever.
- **The lows stay out twice.** 24 dB per octave high-passes sit before and after the shifter, at the low cut but never under 150 Hz.
- **Grains last 80 ms and overlap by half.** Each new grain starts, within 6.7 ms, where its waveform best matches the grain it takes over from (the highest correlation). Without this a held note comes out as several notes around the right one, up to 12 Hz apart, which warbles.
- **Interval has three choices:** an octave (the default), an octave and a fifth, and two octaves. Its id is `interval`, and its choices' are `octave`, `octave_fifth` and `two_octaves`.
- **Each round swaps sides,** so the shimmer widens as it climbs.
- **The mix is the family's:** both sounds are at full level at 50%. The wet level is corrected for half of what Decay adds, in dB, so a 20 s tail doesn't bury the playing.

## Considered Options

- **Shifting part of the sound inside the network's own loop.** Provably stable, but the shimmer would then use up the note's own tail, and Decay would no longer be true.
- **A limiter in the loop** instead of the scaled send. It would hide the growth, and distort or pump on loud playing. There is only a clamp at +24 dBFS, which normal levels never reach.
- **Longer grains without lining up.** They only move the warble closer to the note.

## Consequences

- A held note that lands on one of the network's resonances is louder than the energy sum says. Four of the strongest, at full scale, full shimmer and 20 s, stay within 10 dB of the level without shimmer (`a_held_note_at_full_shimmer_stays_bounded`).
- The first sound of the shimmer comes later at higher intervals: a grain that reads four times as fast has to start further back, about 120 ms on average for two octaves against 40 ms for one.
- The tests measure decay, pitch, level, stability and clicks. They can't say whether it sounds good: that needs a listening check, on a real bass too.
