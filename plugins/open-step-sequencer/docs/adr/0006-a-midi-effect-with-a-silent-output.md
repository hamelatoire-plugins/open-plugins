---
status: accepted (built)
---

# A MIDI effect with a silent stereo output

**Amended by [ADR 0016](0016-rows-of-steps-that-play-samples.md):** the stereo output carries the samples of the rows, and is silent without them. The rest stands.

The note line makes MIDI, not sound. It takes MIDI in and sends MIDI out (`MidiConfig::MidiCCs` both ways) and declares itself to each format the way hosts expect a MIDI effect:

- **CLAP:** a `note-effect`.
- **VST3:** VST3 has no MIDI-effect category, so it's an `Instrument` with a silent stereo output, the layout most hosts need before they load an instrument. A second layout with no audio at all is offered to hosts that allow it. The host routes the plugin's MIDI output to a synth on another track.
- **Audio Unit:** a MIDI processor (`aumi`), which Logic lists under MIDI FX on a software instrument track ([ADR 0013](0013-audio-unit-through-clap-wrapper.md)).

## Considered Options

- **An audio effect that passes audio through:** hosts put it in an audio insert, where most can't send its MIDI anywhere.
- **A built-in synth to preview the pattern:** a synth is a different plugin; the family keeps each tool focused.

## Consequences

- How MIDI output is routed differs between hosts (Reaper and Bitwig route it directly; Ableton Live needs a MIDI track whose input is the plugin's track). The README explains it.
- The output buffer is cleared to silence every block, before the rows' samples are added.
