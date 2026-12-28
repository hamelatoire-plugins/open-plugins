---
status: accepted
---

# 0002: Seeded jitter from a hash

Humanising is random, but the plugin must sound the same on every replay, bounce and host
render. So every offset comes from a hash of `(seed, note, note count, purpose)`, never from a
generator that advances on its own or from the clock. `src/humanize.rs` holds the hash, and its
tests check it is deterministic, in range and centred on zero.

`purpose` keeps velocity, timing and length from moving together: each has its own tag.
The note count, not the time, separates two notes of the same key. The count starts again from 0
when playback starts or the song position goes back, and when the host resets the plugin, so a
replay from the same place and each time round a loop play the same way. Playback from another
place counts from there, so its notes get other offsets.

The seed is a saved parameter. Changing it picks a different but equally repeatable pattern of
offsets.
