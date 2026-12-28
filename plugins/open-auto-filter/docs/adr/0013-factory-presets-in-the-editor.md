---
status: accepted (built)
---

# Factory presets are applied by the editor through the host

The editor has a preset menu with twelve factory presets: slow and stereo sweeps (Slow Sweep, Wide Drift, Notch Swirl), tempo-synced wobbles and rhythms (Quarter Wobble, Eighth Wobble, Triplet Bounce, Sixteenth Chop, Random Steps, Four-Bar Riser) and envelope filters (Funk Quack, Envelope Bloom, Dark Pump). A preset is a list of parameter IDs and plain values in `src/presets.rs`; any parameter it leaves out goes back to its default, so applying a preset always gives the same sound. Mix and output are left where they are, so a preset can be auditioned at the user's level and blend, and so is the envelope's sidechain switch, which follows how the session is routed rather than the sound.

Applying a preset sets each parameter through the host like a knob move, so it's undoable and recorded by automation. There's no preset parameter, and the factory presets save nothing with the session: the menu shows a preset's name for as long as every parameter matches it, and "Custom" once something moves. User presets (ADR 0015) sit in the same menu under these, and the name of the last one used is the only thing they save with the session.

The menu sits in the top row, and every control a preset sets is in the window (the root's ADR 0022).

## Considered Options

- **A preset parameter the host can automate:** switching it would have to set every other parameter from the audio thread, which hosts don't expect, and its saved value could disagree with the knobs.
- **The host's own preset system:** it differs per format and host, and CLAP presets need a preset-discovery factory nice-plug doesn't provide.
- **Presets that only touch the main controls:** most of what makes an auto filter preset is in the others (a wobble's slope and drive, a sample & hold shape, an envelope filter).

## Consequences

- Adding a preset is a new entry in `PRESETS`. Tests check that every value names a real parameter and fits its range, that the choice indices match the enums, that an applied preset is recognised, and that no preset produces NaNs or denormals.
- The presets only use generic names. Don't name them after products or brands.
