---
status: accepted (built)
---

# Simple and advanced views

The window has a simple view, which it opens in, and an advanced one with every control. SIMPLE and ADVANCED in the top bar switch between them.

The root's ADR 0022 gives a plugin one window with every control, and keeps two views only where one would be crowded. This one is: a pad alone has over 30 controls beside its waveform, more than a plugin's whole window usually has, and the pitch and filter envelopes (ADR 0018) took the last free rows. The simple view hides about half of them, and gives their room to the waveform.

- **In both:** the pads and banks, loading and stepping through samples, kits, presets, the waveform with its trim and zoom, tune, level, pan, the filter's type and cutoff, attack, release, one shot or gate, reverse, choke, and the volume, voices and full level.
- **Only in the advanced view:** 16 levels, chopping, fine tune, velocity to level and to filter, resonance, the filter and pitch envelopes, decay, sustain, the output and the MIDI note.

Decay is hidden with sustain, since it does nothing at the default full sustain.

When a hidden setting is away from its default and shapes the selected pad's sound, a line at the foot of the simple view says so ("Also set in Advanced: Pitch envelope"), and clicking it opens the advanced view. `PadValues::hidden_changes` decides what counts: the filter's settings don't while the filter is off. 16 levels counts whichever pad is selected.

The view is saved in the session under the persist key `advanced_view`, the family's key for it. A session saved before the views opens in the simple one.

## Considered Options

- **One window with every control,** as in the rest of the family: tried first, and it fits, but with the waveform at its smallest and no room for another setting.
- **Folding sections:** each could be opened alone, but the waveform's height would change with every click, and a closed section hides its settings just as a view does.
- **Chopping in both views:** it's a main feature, but its settings take two rows for something done once per loop, not while shaping a sound.
- **Opening in the advanced view:** a new user would meet every control at once, which is what the simple view is for.

## Consequences

- A new pad setting goes in one view or both. If only the advanced view shows it, add it to `hidden_changes`.
- A preset that sets a hidden setting, such as Pluck with its decay, shows the line.
- `advanced_view` is a saved identity: renaming it reopens every session in the simple view.
