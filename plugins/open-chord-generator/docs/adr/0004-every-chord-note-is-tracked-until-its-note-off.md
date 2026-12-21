---
status: accepted (built)
---

# Every chord note is tracked until its note-off

A chord that never stops is unusable, so every note-on the plugin sends goes into the chord that is sounding (`Sounding` in `src/lib.rs`), and the chord stays there until its note-offs are sent. The chord is released, with a note-off for each of its notes on the channel it started on, whenever:

- the root changes, or the lowest key is let go with no other keys held (the chord follows the new root);
- the shape, inversion, octave or channel changes, so the chord is restarted with the new settings;
- the plugin is bypassed, or it's reset (the next block releases the chord, since `reset()` can't send events);
- the track stops, since the host ends the block with the notes still tracked.

The chord is released with the settings it was started with, not the current ones, so changing the channel doesn't leave notes hanging on the old one.

## Consequences

- `silence()` is the one place note-offs for the chord are sent. Any new way for the chord to change must go through it.
- Tests check the balance: no chord note is left sounding after the root is released, the settings change or the plugin is bypassed.
