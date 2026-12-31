---
status: accepted
---

# Reverb and Chorus are the synth's MIDI sends

The Reverb and Chorus knobs set RustySynth's reverb and chorus sends, controllers 91 and 93, on all 16 channels. The parameter IDs are `reverb` and `chorus`, from 0 to 1. The defaults are 40/127 and 0, the synth's own, so the knobs change nothing until they're turned.

`process` sends them only when a knob has moved, a new bank has arrived or the synth was reset. It neither allocates nor rebuilds the engine.

## Considered Options

- **Rebuild the engine with its effects off:** rejected. It's a switch rather than an amount, and it interrupts the notes.
- **Effects of our own after the synth:** rejected for now. They would add to RustySynth's, which are already mixed into its output.

## Consequences

- The amounts add to what the bank's zones send, so 0% still leaves the bank's own effects.
- A controller 91 or 93 from the host sets its own channel until that knob moves.
- Separate reverb and chorus outputs stay open in root ADR 0024. If they're built, these IDs keep their meaning: how much is sent.
