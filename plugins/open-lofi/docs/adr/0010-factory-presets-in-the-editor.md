---
status: accepted (built)
---

# Factory presets are applied by the editor through the host

The editor has a preset menu with 25 factory presets. The first five are Cassette, Vinyl, Old Radio, Dusty Sampler and Broken Tape. After them come five for each of four targets: a dusty record, a worn cassette, an old sampler and a cheap radio. A preset is a list of parameter IDs and plain values in `src/presets.rs`; any parameter it leaves out goes back to its default, so applying a preset always gives the same sound. The global controls (Lo-fi, mix, output and oversampling) are left where they are, so a preset can be auditioned at the user's level and blend.

Applying a preset sets each parameter through the host like a knob move, so it's undoable and recorded by automation. There's no preset parameter and nothing extra saved with the session: the menu shows a preset's name for as long as every parameter matches it, and "Custom" once something moves. (User presets, [ADR 0016](0016-user-presets.md), add one persisted field: the selected user preset's name.)

The first five keep the values they had before Wear ([ADR 0018](0018-volume-wear-and-dropouts.md)), the drifts ([ADR 0019](0019-drift-in-every-module.md)), the newer noises ([ADR 0020](0020-noises-with-a-character-of-their-own.md)) and the other distortions ([ADR 0021](0021-more-kinds-of-distortion.md)), so each name still gives the sound it always did. The 20 after them use those.

## Considered Options

- **A preset parameter the host can automate:** switching it would have to set every other parameter from the audio thread, which hosts don't expect, and its saved value could disagree with the knobs.
- **The host's own preset system:** it differs per format and host, and CLAP presets need a preset-discovery factory nice-plug doesn't provide.

## Consequences

- Adding a preset is a new entry in `PRESETS`, after the first five and beside the others of its target. Tests check that every value names a real parameter and fits its range, and that an applied preset is recognised.
- The presets only use generic names. Don't name them after products or brands.
