---
status: accepted (built)
---

# Drums are synthesised, one voice per drum

The drum synth makes its sounds from oscillators and envelopes, with one voice for each drum (kick, snare, clap, hats, tom) played from its own MIDI note. We chose this over samples because the sound is set by a few knobs rather than files, so a session stays small and the same patch sounds the same on every machine. The pad sampler already covers playing samples, so this instrument is the other half.

## Considered Options

- **Sample layers:** the pad sampler's approach. Realistic, but it needs files embedded in the project and a kit folder, and it duplicates the pad sampler.
- **A shared voice for every drum:** one oscillator with a dozen presets. Smaller, but a snare and a kick need different structures (a noise path, a second oscillator), so the voices differ in more than their settings.
- **One voice per drum (chosen):** each drum is its own small structure, and the parameters are the knobs of that structure.

## Consequences

- Voices are fixed-size structs in the plugin, so `process` allocates nothing.
- No footswitch or host-visible change adds latency: the voices have none.
- Each drum's controls are new parameters at the end of the list. Nothing is renumbered, so a later drum can't break a saved session.
- Drum sounds differ from a sampled kit. That's the point, but it means the snare and hats need listening on a real kit before they ship.
