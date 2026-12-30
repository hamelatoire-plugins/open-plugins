---
status: accepted (built)
---

# Auto finds the delay and the polarity, once

A switch, **Auto** (`auto`, off by default), finds how the two channels line up. It waits for sound, listens to one second of it, and correlates B with A at every lag up to 10 ms either way. The strongest correlation gives the delay, and its sign gives the polarity. Then it stops and keeps the result. Turning **Auto** off and on searches again.

- **On the audio thread, with a fixed share of the work per sample.** Each sample adds one product to each lag's running sum: 961 at 48 kHz, in one loop over flat arrays. After the last sample, one pass over the same lags picks the best. Nothing allocates, and the work doesn't grow with the time listened to. Rates from 88.2 kHz are averaged down to 44.1 or 48 kHz first, so they cost no more per second, and a parabola through the peak gives back the finer steps.
- **Auto holds back whichever channel is early,** where **Delay** can only hold B back. Both fit in the same 10 ms, so the latency stays as it was.
- **While it's on, Auto replaces Delay and Invert B.** A plugin can't move its own controls from the audio thread, and its window may be closed. Those two keep their values for when Auto is turned off.
- **The result is saved with the session** (the persisted field `found`, in ms and polarity), so a session opens lined up and an offline render doesn't depend on the first second of sound.
- **A weak match is no match.** Below a correlation of 0.4 either way, or when either channel averages less than -60 dBFS, the channels stay as they came and it listens to the next second.
- **The nearest of equal matches wins.** A steady note matches itself again a period later, and upside down half a period later.
- **The full band is used,** not only the lows. The lows carry most of a bass's energy, so they decide anyway, and the highs tell the repeats of a steady note apart.

Every change of delay or polarity, from Auto or by hand, fades over 10 ms.

## Considered Options

- **A background thread,** as `docs/design.md` first had it: the result would arrive at a different moment on every run, so two renders of one song could differ, and the host's block size would matter.
- **Following the sound all the time:** two mics don't move during a song. A delay that did would sound like a chorus.
- **Adding Delay and Invert B on top of what Auto found:** useful for a fine adjustment by ear, but a value set before Auto was turned on would spoil its result, with nothing on screen to say so.

## Consequences

- Only the window shows what Auto found, and how well the channels matched there. How well isn't saved with the session.
- The 0.4, the one second and the full band were chosen on made-up signals. They need checking on two real mics and on a real DI and amp.
- `the_block_size_never_changes_the_search_or_the_sound` and `searching_never_allocates` hold the rules about the audio thread.
