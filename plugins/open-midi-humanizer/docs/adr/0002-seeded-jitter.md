# 0002: Seeded jitter from a hash

Status: accepted

Humanising is random, but the plugin must sound the same on every replay, bounce and host
render. So every offset comes from a hash of `(seed, note, note count, purpose)`, never from a
generator that advances on its own or from the clock. `src/humanize.rs` holds the hash, and its
tests check it is deterministic, in range and centred on zero.

`purpose` keeps velocity, timing and length from moving together: each has its own tag.
The note count, not the time, separates two notes of the same key, so a loop plays the same
way each time round.

The seed is a saved parameter. Changing it picks a different but equally repeatable pattern of
offsets.
