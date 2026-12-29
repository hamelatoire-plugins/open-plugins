---
status: accepted (built)
---

# Each pad has a pitch envelope, a filter envelope and velocity to filter

All three are off by default, so a project, kit or preset saved before them sounds exactly as it did.

- **Pitch envelope:** each note starts up to 48 semitones above or below the pad's pitch and settles on it. A short drop adds punch to a kick or a tom.
- **Filter envelope:** each note starts up to 8 octaves above or below the cutoff and settles on it.
- **Velocity to filter:** the softest notes lower the cutoff by up to 8 octaves, so a soft hit is darker, not just quieter. The cutoff on the slider is the one a full-velocity note gets. A negative amount raises the cutoff instead. Full level and 16 levels set the velocity it reads, as they do for the level.

Both envelopes are a fall and nothing else: full at the start of the note, then exponential, with a decay time that is how long they take to fall 60 dB, as the amp envelope's is (ADR 0006). They ignore the note-off. The voice reads the times when it starts and the amounts as it plays, so moving an amount is heard at once.

They live in the root `crates/sample-voice`, which moves the pitch and the cutoff every 8 samples, counted across blocks, so the host's block size never changes the sound. Velocity to filter is `PadValues::cutoff_for`.

## Considered Options

- **A full attack, decay, sustain and release for each:** eight more sliders a pad, in a window with no room for them. A slow opening is rarer on drum hits, and a negative amount gives one.
- **One envelope for both:** fewer sliders, but a kick's pitch drop is much shorter than a useful filter sweep.
- **Using the amp envelope for the filter:** free, but a one-shot drum usually has full sustain, so the filter would never move.
- **Velocity on the envelope's amount rather than on the cutoff:** does nothing until the envelope is on.

## Consequences

- `pitch_env`, `pitch_env_ms`, `filter_env`, `filter_env_ms` and `filter_velocity` are saved in projects, kits and user presets, so they keep these names. An older version of the plugin ignores them.
- A pitch envelope that starts above the pitch uses the sample up faster, so the hit ends a little sooner.
- Open Step Sequencer plays its samples with the same voice and leaves all of this off.
