---
status: accepted (built)
---

# An arpeggiator as a MIDI effect synced to the host

Open Arpeggiator takes the notes a player holds and plays them back one at a time, in a pattern, on a grid of the host's tempo. It's a MIDI effect like Open Step Sequencer ([its ADR 0006](../../../open-step-sequencer/docs/adr/0006-a-midi-effect-with-a-silent-output.md)): it makes MIDI, not sound, and the host routes its output to a synth.

## Decisions

- **Steps are on the song's grid**, as in the step sequencer ([its ADR 0003](../../../open-step-sequencer/docs/adr/0003-steps-locked-to-the-song-position.md)): step `n` starts `n` step lengths into the song, on the first sample at or after it. So loops, jumps and tempo changes are followed, and a bounce matches what was heard. There is no clock of its own, so nothing plays while the host is stopped.
- **The pattern starts from its first note** when a key is pressed with none held, when playback starts, and when the song jumps or loops. So every chord begins on its own first note, whatever step of the song it falls on, and every pass of a loop is the same. Keys changed while another is held (legato) carry the pattern on.
- **A jump is a move of more than 1/32 of a beat** from where the last block ended. The step sequencer's limit is 0.001. A tempo that ramps inside a long block lands further off than that, which would restart the pattern here.
- **Directions**: Up, Down and Up-down go by pitch, whatever order the keys were pressed in. Up-down doesn't repeat the top and bottom notes. As played goes by the order they were pressed. Random is a hash of the **Seed** and the song's step ([the sequencer's ADR 0007](../../../open-step-sequencer/docs/adr/0007-chance-from-a-seeded-hash.md)), so it plays the same way from the same song position.
- **Held keys**: up to 16. Pressing one that is already held moves it to the end, and a full hold drops the oldest.
- **Octaves** from 1 to 4: the held keys repeat 12 semitones higher per octave. Notes above MIDI's top note (127) are left out of the pattern.
- **Rate** is a note value, 1/4 to 1/32, straight, triplet or dotted, with the step sequencer's ids. **Gate**, 5% to 100% of a step, is the note's length.
- **Each note keeps its key's velocity and channel.**
- **One note sounds at a time, and it's remembered until its note-off is sent.** A step ends the note before it, on the same sample at the latest. A stop, a jump, a bypass, a reset and the release of the last key end it at once.
- **Only the notes are replaced.** Pitch bend, controllers, channel pressure and program changes go through. Pressure and expression for a single note stop here, because that note isn't the one sounding. "All notes off" and "all sound off" also release the held keys.
- **Bypass** passes everything through. The held keys are still followed, so the arpeggio takes over when it ends.

## Considered Options

- **The pattern's place worked out from the song's step**, as the sequencer does: a chord of three keys would start on a different one of its notes each bar.
- **Playing while the host is stopped**, on a clock of its own: handy for trying a chord, but it drifts from the song. It can be added later as a setting.
- **Latch** (keep the arpeggio going after the keys are released). Deferred: it needs a clear rule for the held keys after release, and it's easy to add later as a parameter.
- **An audio effect** that passes sound through: hosts put it in an audio insert, where most can't send its MIDI anywhere.
- **A built-in sound**: a synth is a different plugin; the family keeps each tool focused.

## Consequences

- The timing is `src/arp.rs` and the order `src/order.rs`. Both can be tested without a host, and `src/tests.rs` runs the whole plugin on a simulated one.
- `notes_land_on_the_exact_sample_at_any_tempo_rate_and_block_size` and `nothing_hangs_after_a_stop_a_bypass_a_reset_or_new_settings` hold the two rules that matter most.
- A key pressed just after a step waits for the next one.
- Settings are read once per block.
- While a key is held, the plugin asks the host to keep it running, because its silent output would otherwise let some hosts suspend it.
- Latency: none.
