---
status: accepted (built)
---

# A is the track, and B is the sidechain

**A is the plugin's own input, and B is its sidechain input.** The plugin holds no sound and no settings of its own. **Compare** picks which of the two you hear, and **Level Match** turns B to A's loudness.

A plugin only sees what the host sends it, and a sidechain is the one second signal every major format lets a host send. Routing another track, or the same track before an effect, to a plugin's sidechain is something hosts already do for compressors. So both sounds are really there at the same time, and the plugin can measure and switch between them at any moment.

## The match

- **A is never changed.** On A, the plugin is a bit-exact bypass. Only B is turned, by up to 24 dB either way. The skeleton turned whichever of the two was heard to the other's loudness, so once both had been heard they swapped levels.
- **Both are measured all the time,** heard or not, so there's no need to play one and then the other first.
- **Loudness is K-weighted,** as in a loudness meter: lows count less and highs more than in a plain average. It's measured in steps of 0.1 s and averaged over about 3 s.
- **A step counts only when both are above -70 dB.** A pause, or a sidechain with nothing in it, keeps the last match.
- **B's gain glides** over each 0.1 s step, and a switch between A and B fades over 10 ms.
- **The steps are counted in samples across the host's blocks,** so the block size never changes the sound, and the plugin needs no exception from the family's conformance test (the root's ADR 0014).

## Considered Options

- **Two snapshots of a processor inside the plugin,** which `docs/design.md` recommended: it compares only the plugin's own effect, so it would need one, and other plugins have the same button for theirs.
- **One input, with Compare automated together with the change to judge,** as the skeleton worked: only one of the two exists at a time, so the match is always from the past, and setting it up takes longer than the comparison.
- **Two copies of the plugin that share a buffer:** hosts can run them in separate processes, in any order, and with different delays.
- **Recording A and playing it back as B:** it needs memory for the whole passage and a transport in step with the host's.

## Consequences

- The user has to route a track to the sidechain. With nothing routed, B is silent. The `README.md` says so.
- Lining the two up in time is the host's job, through its latency compensation. A few hosts don't compensate a sidechain.
- Raising a quiet B can take its peaks over full scale. There is no limiter, because it would change what is being judged.
- The saved IDs `compare` and `match` keep their meaning.
