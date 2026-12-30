---
status: accepted (built)
---

# The window holds the waveform still, from samples the audio thread copies

The picture shows the shape of the wave, over milliseconds or beats. A picture of the newest samples jumps about on every frame, so something has to choose where each one starts. **Hold** chooses what: the pitch, a level or the song's tempo. The audio thread only copies samples. All the choosing and drawing happens in the window.

## Time ranges

- **Pitch and Level show 1 ms to 1 s,** 20 ms by default (`time`). At 1 ms a 1 kHz wave fills the window, and 1 s holds a whole kick and its tail.
- **Tempo shows ¼, ½, 1, 2, 3, 4 or 8 beats,** 1 by default (`beats`). A beat is a quarter note, as hosts count them.

## What holds it, and what happens without it

**Pitch** (`PitchHold`). The root's `crates/pitch-detect` finds the note, from 25 Hz to 1.5 kHz, in the sound being shown. The picture then starts where the note's fundamental crosses zero upwards. That place comes from the fundamental's phase over four periods, to a fraction of a sample, so harmonics and extra zero crossings don't move it. It keeps nothing from one frame to the next but the last few readings of the note, so it can't drift.

- *With no pitch,* as in drums or a chord, or a note whose fundamental is missing (40 dB under the whole), it starts at an upward crossing of zero instead.

**Level** (`LevelTrigger`). The picture starts a tenth of its width before the sound crosses **Level**, upwards or downwards (**Slope**).

- **Hysteresis:** the sound must first go past the level the other way by a tenth of its recent peak, so noise around the level doesn't count as a crossing.
- **One picture at a time:** the next crossing counts only once the picture is complete. A hit is shown from its attack, and its ringing doesn't replace it halfway.
- **It runs on every sample,** in order, so the result doesn't depend on the window's frame rate or the host's block size.
- *With no crossing,* the last picture stays for 2 seconds, long enough for a hit on every beat at 30 BPM. Then the window shows the newest sound as it comes, and says so. The wait is a quarter of a second when **Pitch** falls back on this.

**Tempo** (`Sweep`). Every sample goes to its place in the song: its beat, modulo the beats shown. The picture is drawn from left to right over the last pass, which stays, dimmer, until it's drawn over.

- **A loop or a jump** starts drawing at the new place at once, without a line across from the old one. A loop that ends inside a block wraps at its sample.
- **With the song stopped,** or a host that gives no position, the beats run on from where they were at the host's tempo, or 120 BPM without one. The window says it isn't following the song. Starting it is a jump like any other.

**From** (`from`) chooses whether the track or the sidechain is watched, for Pitch and Level.

## How samples reach the window

- **`Ring` holds 65,536 frames of atomics:** the track, the sidechain and the beat of each sample. Only `process` writes it, without locking or allocating, and only while the window is open.
- **The sidechain is drawn in time with the track** because the two are one atomic value: no picture can hold one without the other.
- **The window copies new frames into a `History` of its own,** long enough for the longest picture and wait. If it stops for over half a ring (0.7 s at 48 kHz, 0.17 s at 192 kHz), it starts a new history rather than join sounds that weren't together.

## How short peaks stay visible

Up to one sample per column, straight lines join the samples. Beyond that, each column is drawn from its lowest to its highest sample, and both ends are shared with its neighbours. So a click of one sample shows at any range (`one_sample_is_never_lost_at_any_range`). `Sweep` keeps the lowest and highest of each of its 2048 columns.

## The sound

It passes through bit for bit, with no latency. Only a NaN or an infinity is changed, to silence, as in the rest of the family. No control changes the sound.

## Considered Options

- **Choose the start on the audio thread:** the pitch would cost processor time in the song, for a picture. A picture would also have to be handed over whole.
- **Line each picture up with the last by correlation:** it also works with no fundamental, but small errors add up, and the picture wanders.
- **Show a number of the note's periods instead of a time:** the picture would keep its width from note to note, but the time axis would change with each. It can be added later.
- **Wait for a crossing for ever:** a level set too high then looks like a broken plugin.
- **Scroll in Tempo:** nothing would hold still.
- **Average the samples in a column:** smoother, and it hides the clicks an oscilloscope is there to show.
- **Draw a curve through the samples, as a converter does:** truer near the top of the hearing range at 1 ms, but slower. Joined samples are what a wave editor shows.

## Consequences

- Each instance keeps 1 MB for the ring, and 2 MB more at 48 kHz (8 MB at 192 kHz) once its window opens.
- Closing the window forgets the picture.
- The picture is of the past: at least two periods of the note in Pitch, and until the picture is complete in Level.
- The defaults, the ranges, the hysteresis and the two waits were chosen on synthetic signals. They need a look with real sounds before the first release.
