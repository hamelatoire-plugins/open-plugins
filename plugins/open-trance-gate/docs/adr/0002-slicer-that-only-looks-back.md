---
status: accepted (built)
---

# The slicer only looks back

**Slicer** plays the bar's eighth notes in another order, before the gate. ADR 0001 left it for later
because moving audio seemed to need latency. It doesn't if a slice can only be one that has already
been heard: each place in the bar plays its own eighth or an earlier one of the same bar. That is a
delay of a whole number of eighths, held until the next slice.

- **Four built-in orders** (`Order` in `src/slicer.rs`): Repeat, Double, Shuffle and Turn back. Off is
  the default. `no_order_plays_a_slice_before_it_is_heard` holds the rule for any added later.
- **Within the bar only,** so a slice plays over the chord it came from more often than not.
- **Slices play at their own speed and pitch.** A slice's delay is worked out from the tempo at its
  start. While the tempo ramps, a slice can start a little off its source's edge.
- **Every change crossfades over 3 ms,** and one that comes during a crossfade waits for its end. So a
  loop, a jump or a stop never clicks.
- **What wasn't heard passes the live sound.** After a start, a loop or a jump, the audio before it
  isn't what comes before it in the song, so it isn't played. A loop sounds the same each time round.
- **The buffer is 5.5 seconds,** allocated in `activate` even with the slicer off, because a parameter
  can't allocate. That is seven eighths at 40 BPM. A slice from further back passes the live sound.

## Considered options

- **Play the last bar in any order:** allows every order, such as a full reverse, but the sound is a bar
  behind the song and plays over the wrong chord.
- **A bar of latency:** allows every order in time, but the latency would change with the tempo, which
  a plugin can't do while it plays (Open Bass Pedalboard ADR 0078).
- **Stretch a slice when the tempo changes:** changes the sound for a case that lasts one slice.

## Consequences

- No order can bring a later note forward.
- The crossfade softens the first 3 ms of a slice's attack.
- Whether the orders are useful on a real bass is still to be heard.
