---
status: proposed
---

# An arpeggiator as a MIDI effect synced to the host

Open Arpeggiator takes the notes a player holds and plays them back one at a time, in a pattern, on a grid of the host's tempo. It's a MIDI effect like Open Step Sequencer ([ADR 0006 in that repository](https://github.com/hamelatoire-plugins/open-step-sequencer/blob/main/docs/adr/0006-a-midi-effect-with-a-silent-output.md)): it makes MIDI, not sound, and the host routes its output to a synth.

## Decisions

- **Held keys, in press order.** The arpeggio plays the keys the player is holding. Keys are kept in the order they were pressed in a fixed-size array (16 keys); pressing a key already held moves it to the end, and a full hold drops the oldest key. This is the order the Up, Down and As-played directions use.
- **Steps locked to the song position**, as in the step sequencer ([its ADR 0003](https://github.com/hamelatoire-plugins/open-step-sequencer/blob/main/docs/adr/0003-steps-locked-to-the-song-position.md)): step `n` starts at `n` steps of the song, so loops, jumps and tempo changes are followed and bounces match what was heard. No free-running sample counter.
- **Directions**: Up, Down, Up-down (walks up then down without repeating the top and bottom notes), As played, and Random. Random is a hash of a seed and the step, so the same seed plays the same way from the same song position ([its ADR 0007](https://github.com/hamelatoire-plugins/open-step-sequencer/blob/main/docs/adr/0007-chance-from-a-seeded-hash.md)).
- **Octaves** from 1 to 4: the held keys repeat up by 12 semitones per octave, in order, so the cycle is the held keys times the octaves.
- **Gate** from 5% to 100% of a step sets the note length. Every note-on is tracked until its note-off ([its ADR 0005](https://github.com/hamelatoire-plugins/open-step-sequencer/blob/main/docs/adr/0005-every-note-is-tracked-until-its-note-off.md)); stopping, releasing all keys or bypassing sends a note-off for every sounding note.
- **Rate** is a note value as in the step sequencer (1/4 to 1/32, straight, triplet or dotted), and **Bypass** passes incoming MIDI through unchanged.

## Considered Options

- **Latch** (keep the arpeggio going after the keys are released). Deferred: it needs a clear rule for the held set after release, and it's easy to add later as a parameter.
- **An audio effect** that passes sound through: hosts put it in an audio insert, where most can't send its MIDI anywhere.
- **A built-in sound**: a synth is a different plugin; the family keeps each tool focused.
- **Sample-accurate free-running clock**: rejected for the same reason as the step sequencer; it drifts from the song and breaks bounces.

## Consequences

- The ordering is pure functions in `src/order.rs`, tested without a host.
- The skeleton (this ADR's first build) tracks held keys and outputs silence. The arpeggio's own note-ons and note-offs are the next pull request.
- Latency: none. The arpeggio plays on the step grid and reports no latency.
