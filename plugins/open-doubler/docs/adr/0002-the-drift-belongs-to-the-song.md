---
status: accepted (built)
---

# The drift is random, and belongs to a place in the song

A second take is never late or out of tune by the same amount for long. Each voice's timing and pitch wander around its delay and its detune, by up to what the two Drift knobs say: 20 ms and 30 cents at most. The two knobs are shared by the voices, but no two voices move together (`src/drift.rs`).

**How it moves:** random points, 0.4 seconds apart for the pitch and 0.9 seconds for the timing, joined by smooth curves. The curve never leaves its range (`the_drift_stays_in_its_range`).

**The pitch and the timing are apart.** Moving a delay bends the pitch: 10 ms over half a second is 35 cents. So the timing drift only moves the place a voice should be at, and the voice gets there by the jumps of [ADR 0001](0001-a-voice-is-the-take-at-its-own-speed.md). The pitch drift changes its speed, and is the only thing that does. A voice is then within its timing drift and 8 ms of its delay.

## Why a bounce matches

The random points come from the song's position, not from a generator that runs on. Bar 12 drifts the same way in every pass, every bounce and every loop. The jumps depend on what a voice has played since the song started, so every voice goes back to its delay when the song starts or moves.

- **Playing or bouncing from the same place gives the same sound** (`the_song_sounds_the_same_each_time_it_plays_from_the_same_place`), if the track was silent just before. If not, what was still in the delay line can change a jump.
- **From another place,** the drift is still the same at each bar, but the jumps fall elsewhere, so two bounces that start at different bars aren't identical.
- **With the transport stopped,** or a host that gives no position, the drift runs on from where it was. After a reset it starts again from zero.
- **Two instances with the same settings drift alike.** To make two tracks differ, give their voices other delays and detunes.

## Considered Options

- **A generator that runs on:** simpler, but a mix would never bounce the same way twice.
- **A seed saved in the project:** makes two instances differ, but adds a control that says nothing about the sound. It can be added later, with today's drift as its default.
- **Drift for each voice:** eight knobs in place of two, for a difference that a voice's own delay and detune already make.
- **An LFO:** it repeats, which is what a chorus sounds like.

## Consequences

- The host's position may be off by a few samples from block to block. Only a difference of more than 5 ms counts as a move (`a_host_that_is_a_few_samples_off_does_not_move_the_voices`).
- Once released, a change to the points or the curve changes how every project bounces.
