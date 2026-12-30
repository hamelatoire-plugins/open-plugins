---
status: accepted (built)
---

# How the rider hears the level and moves the gain

Open Level Rider turns a voice, a bass or a solo up and down as a hand on the fader would. It works out one slow gain from how loud the track sounds and applies it to every channel alike. It never follows single notes, so it doesn't sound like a compressor.

The tests play made-up phrases through it. It hasn't been heard on a real voice, bass or solo yet, only measured. That's due before the first release, which makes its parameters permanent.

## Decisions

- **Level is momentary loudness:** K-weighted, over a sliding 400 ms, as ITU-R BS.1770 has it, read every 10 ms. So the target is in LUFS, and is the number a loudness meter's momentary reading shows. The weighting is `crates/k-weighting`, shared with Open Loudness Meter and Open Limiter.
- **What it rides is a phrase, not that reading:** the loudest reading of the last 400 ms. The gaps between syllables and notes then don't count as quiet (`Phrase` in `src/rider.rs`).
- **A falling level is never followed up.** The gain rises only while the phrase is steady: not while it falls faster than about 1 dB a second, as a note does when it rings out, and not while it's still climbing, as a phrase does when it starts. It also stops rising in a gap, once the reading is 3 dB under the phrase or the last 50 ms are below *Hold below*, because the next sound may be a breath. A cut waits for none of these, because a loud word can't wait.
- **It holds in silence.** Below *Hold below*, −40 LUFS at first, the gain stays where it is, for as long as the silence lasts. So breaths, noise and room tone come out no louder than they already were. A hand on a fader waits for the next phrase the same way. It doesn't go back to 0 dB, which would be a move nobody asked for.
- **Speed limits how fast it moves,** 10 dB a second at first when turning up, and always twice that when turning down, because a phrase that sticks out is worse than one that's a little low. Close to its goal the gain slows, over 100 ms. The gain is worked out for every sample, so nothing steps or clicks.
- **Range limits how far it goes,** up and down alike: 6 dB at first, 18 at most. At 0 dB the output is the input, bit for bit.
- **Nothing looks ahead, so it adds no latency.** A loud phrase after a quiet one starts too loud, for as long as the cut takes. That's the price of using it while recording, and what a hand does too.

### Above the mix

- **The mix is measured the same way,** from the sidechain, over a second instead of 400 ms, so a single drum hit doesn't move the voice. The target is then the mix's loudness plus *Distance*. The sidechain should have the mix without the track itself.
- **The rules above hold for the mix too:** a mix that's fading or stopping isn't followed down, because the voice would be turned down with it. Once a quieter part of the song is steady, it's followed.
- **When the mix goes silent, its last level stands.** A voice left alone in a break stays where it was.
- **When the sidechain has never had sound,** because nothing is connected or the song hasn't started, there's nothing to ride against, so the gain holds. From the start that's 0 dB: the track passes through untouched, and the window says it's waiting. It doesn't fall back to the set level, because the gain would then jump to another target when the mix comes in.

### Independent of the host

The readings are counted in samples across blocks, never in blocks. The conformance test checks the block size (root ADR 0014), and `the_ride_is_the_same_at_every_sample_rate` the sample rate.

## Considered Options

- **Open Auto Gain's rule for a falling note,** a fast reading 6 dB under a slow one: it compares two signals that fall together, so missing a slow fall does no harm there. Here it would let a bass note that loses 6 dB a second be pushed up all the way.
- **A flat RMS level:** simpler, but a bass would read far louder than it sounds beside a voice, and the target would match no meter.
- **Looking ahead:** it would catch the start of a loud phrase. It needs a good part of the 400 ms to be any use, which rules out recording through it.
- **A gain that returns to 0 dB in silence:** the first word of each phrase would be the one that's wrong.
- **Telling breaths from the voice by their sound:** a level you can see in the window is easier to trust and to correct. A breath is also short, and follows a phrase that's falling, so the rules above hold through most of them even above *Hold below*.
- **A lower limit of its own for turning down, and an attack and a release:** two more knobs each, for what one *Range* and one *Speed* do.

## Consequences

- *Hold below* has to sit between the breaths and the quietest phrase. The window draws it across the level, so you can see both.
- After a loud phrase with no gap, a quieter one is turned up only about a second later: the reading, the phrase and the check for a fall each take their part.
- A level that falls slower than 1 dB a second is ridden like any other, which is what keeps a long, slowly fading phrase in place.
- A mono track reads 3 LU lower than the same sound on both channels of a stereo one, as on a meter.
- To settle by ear: the starting values, the 1 dB a second that counts as falling, how much faster a cut is, and the second the mix is measured over.
- Not built: factory presets, which wait for that listening, and writing the ride to the host's automation.
