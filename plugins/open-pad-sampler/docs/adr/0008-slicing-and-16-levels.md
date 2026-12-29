---
status: accepted (built)
---

# Slicing and 16 levels

**Chop to pads** spreads the part of its sample that the selected pad plays, between its start and end markers, over up to 64 pads from the selected one, each with its start and end set, all sharing one decoded sample and copying the selected pad's other settings. The cuts come from an **even grid** or from **transients** (`src/chop.rs`): the level in 256-frame hops is compared with the average of the four before it, a rise above 3 to 12 dB (the sensitivity setting) is an onset, the strongest onsets at least 50 ms apart are kept, and each cut lands on the quietest frame just before its onset so the attack stays whole.

Chopping leaves the first pad with only its first slice. **Chopping it again starts over from the part that was chopped,** as long as its trim hasn't been moved since, so trying another number of slices or sensitivity doesn't cut up that slice (`chopping_cuts_the_trimmed_part_and_can_be_done_again`). The window remembers this and nothing saves it: in a reopened project, double-click the waveform first to get the whole sample back. The waveform shows the cuts beforehand, with **Preview** on or the pointer on the chop controls, from the same function that makes them.

**16 levels** makes the 16 pads of one bank play one source pad's sound, by **velocity** (pad 1 softest, pad 16 loudest, whatever you hit them with) or by **tune** (pad 1 seven semitones down to pad 16 eight up, pad 8 as tuned). It's a setting of the kit, saved with it, and it works at the point where a note is turned into a voice (`LevelsValues::layer`), so MIDI and clicks behave the same. Full level overrides the layer velocity.

## Considered Options

- **Always chopping the whole sample,** as it did at first: a loop with a count-in or a tail needed another editor to cut it first.
- **A transient detector on a spectral flux:** better on dense material, but needs an FFT for a tool that's used on drum loops. The level rise works for them.
- **Copying the sample per pad for slices:** wasteful and it would bloat the project; they share one `Arc` and one saved copy.

## Consequences

- Chopping overwrites the target pads' sample and settings, but keeps their MIDI notes.
- Transient detection is a starting point: fix a cut by dragging the pad's start and end markers, zoomed in, or by typing its Start and End.
