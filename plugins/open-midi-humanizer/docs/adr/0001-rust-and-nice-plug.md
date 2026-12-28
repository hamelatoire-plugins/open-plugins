---
status: accepted
---

# 0001: Rust and nice-plug, a MIDI effect with a silent output

The plugin is written in Rust with nice-plug and egui, the same stack as the other open
plugins, pinned to the same nice-plug revision as `open-step-sequencer`.

It is a MIDI effect (note effect in CLAP terms). It has no audio processing. Like the step
sequencer (its ADR 0006), it declares a silent stereo output first, since many hosts only load
a VST3 instrument that has one, and no audio at all after it.
