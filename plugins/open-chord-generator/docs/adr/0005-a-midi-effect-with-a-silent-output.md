---
status: accepted (built)
---

# A MIDI effect with a silent output

The plugin makes MIDI, not sound, so it's a MIDI effect in the CLAP sense (`ClapFeature::NoteEffect`), and in VST3 it's an instrument, as the sibling MIDI effect, `open-step-sequencer`, is. Its audio layouts are a silent stereo output first, then none at all, so a host that needs an audio output can load it and a host that allows none can skip it. Its MIDI in and out are both `MidiCCs`, so it can sit in a MIDI chain ahead of a synth.

## Consequences

- The chord must reach a synth or a sampler to be heard. The README says so.
- Audio is never touched: `process` zeroes the output and returns, and the plugin reports no latency (a chord is sent at the note's own timing).
