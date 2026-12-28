---
status: superseded by ADR 0015
---

# The pitch is shifted with overlapping grains, for any sound

Open Formant Shifter started from Open Pitch Shifter's granular engine, which shifts any sound but moves the formants with the pitch. The pitch-synchronous engine of [ADR 0015](0015-formant-shifter-and-harmoniser-design.md) replaced it before the first release, so no session was ever saved with it. [Open Pitch Shifter's ADR 0003](../../../open-pitch-shifter/docs/adr/0003-granular-pitch-shifting.md) describes the granular engine and the options weighed.

## Consequences

- Chords, drums and mixes, which the granular engine could shift, now come out rough. Open Pitch Shifter is the plugin for those.
