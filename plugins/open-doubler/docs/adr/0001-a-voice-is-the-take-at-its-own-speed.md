---
status: accepted (built)
---

# A voice is the take at its own speed, with a jump back now and then

Each voice reads the delay line at a steady speed of its own, which is its detune. A voice 10 cents up reads 5.8 ms too fast each second, so it slips away from its delay and has to come back. **It comes back in one crossfade of 15 ms, to a place where the sound is the same, and it waits for a good one** (`src/voice.rs`):

- **Up to 4 ms from its delay,** it's left alone.
- **From 4 to 8 ms,** it looks for a jump every 4 ms: to the other side of its delay, up to 7 ms from it, where the next 15 ms are most like what it would have played. At first it takes only a place that's 97% alike, such as a whole number of periods of a note, or silence. The further it slips, the less it asks for.
- **Past 8 ms,** it jumps to the best place there is.

Everything between two jumps is the take itself, a little faster or slower. The formants move with the pitch, by a semitone at most.

**There's no latency.** The copies are meant to be late, so a voice always has what it needs to read. Its delay goes from 10 to 100 ms, because a voice may slip 8 ms towards the input. The dry sound is multiplied by its level and nothing else (`the_take_passes_bit_for_bit_with_the_voices_off`, `the_take_comes_out_at_once_and_untouched_with_the_voices_on`).

## What it does to transients

Between two jumps, an attack is as sharp as in the take. One that falls inside a jump can be heard twice, up to 15 ms apart, so the wait for a good place is what protects it. Measured on 201 clicks over a held chord of four strings, against the 60 ms grains of Open Pitch Shifter with Correlate:

| Detune | Jumps a second | Clicks doubled, by the voice | By the grains |
|---|---|---|---|
| 10 cents | 0.5 | 0 | 0 |
| 30 cents | 2 | 0 | 1 |
| 100 cents | 6 | 13 | 28 |

Levels were read every 50 ms on noise, where no two places are alike. The voice wavers by 0.09 dB around its mean, against 0.24 to 0.33 dB for the grains and 0.08 dB for the noise itself. On single notes and a chord the two are about the same. On a low E of a bass, 41 Hz, whose period is longer than a jump, the voice holds as steady as on a guitar.

`an_attack_is_not_played_twice`, `a_jump_keeps_the_level`, `a_voice_is_out_of_tune_by_its_detune_at_every_sample_rate` and `a_voice_stays_near_its_delay_however_far_it_is_detuned` hold these.

## Considered Options

- **Open Pitch Shifter's grains, in a shared crate:** two grains always overlap, 33 times a second, so the sound is always a crossfade of two places. That's right for an octave, where a voice would have to jump some 90 times a second, and is more than a few cents need. Open Pitch Shifter is unchanged.
- **The shifter that follows a note, `crates/psola`:** keeps the formants, but needs one clear pitch and adds 80 ms. Chords break.
- **An LFO on the delay, as in Open Chorus:** no jumps, but the pitch goes up and down and never stays.
- **Jump as soon as the voice has slipped far enough:** simpler, but jumps then land on attacks.

## Consequences

- A detuned voice is within 8 ms of its delay, not exactly on it. With no detune and no drift it goes to its delay exactly, and stays.
- Past half a semitone the jumps come often enough to double some attacks. That's a loose double on a voice, but can be heard on a picked guitar.
- A change of delay is a jump too, so dragging a voice never bends its pitch.
- The search compares 64 points of about 240 places at one sample, then every sample of the best one. It's at most once every 4 ms for each voice, unless one has to jump.
