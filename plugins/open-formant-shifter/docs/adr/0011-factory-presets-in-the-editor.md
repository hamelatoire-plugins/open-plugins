---
status: accepted (built)
---

# Factory presets are applied by the editor through the host

The editor has a preset menu with thirteen factory presets: Heavier Body, Lighter Body, Fifth Above, Octave Above, Power Chord, Third In Key, Triad In Key, Wide Double, Drop Tuning, Bass To Baritone, Deeper Voice, Smaller Voice and Backing Singers. A preset is a list of parameter IDs and plain values in `src/presets.rs`; any parameter it leaves out goes back to its default, so applying a preset always gives the same sound.

The MIDI control and its root note are left where they are, since they belong to how the plugin is played, not to the sound: a preset can be picked while a keyboard is playing it. So are the key and the scale, which belong to the song. Whether the voices snap to them is part of the preset. Unlike the other plugins, Mix is part of the preset, since it decides how much of the original is heard.

Applying a preset sets each parameter through the host like a knob move, so it's undoable and recorded by automation. Factory presets add nothing to the session: the menu shows a preset's name for as long as every parameter matches it, and "Custom" once something moves. User presets sit beside them in the same menu, as JSON files ([ADR 0013](0013-user-presets.md)).

## Considered Options

- **A preset parameter the host can automate:** switching it would have to set every other parameter from the audio thread, which hosts don't expect, and its saved value could disagree with the knobs.
- **The host's own preset system:** it differs per format and host, and CLAP presets need a preset-discovery factory nice-plug doesn't provide.
- **Keeping Mix out of the presets, like the other plugins:** a preset would then sound different at each mix, and one that wants some of the original couldn't ask for it.

## Consequences

- Adding a preset is a new entry in `PRESETS`. Tests check that every value names a real parameter and fits its range, that an applied preset is recognised, and that every preset plays a note at a sane level without NaNs.
- No preset changes the latency (ADR 0015).
- The presets only use generic names. Don't name them after products or brands.
