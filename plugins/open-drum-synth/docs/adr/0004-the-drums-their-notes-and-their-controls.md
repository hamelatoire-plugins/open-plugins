---
status: accepted (built)
---

# The drums, their notes and their controls

Six drums, each on its General MIDI note, with the same four controls. The numbers that make each sound are constants at the top of its file.

| Drum | Note | How it's made |
| --- | --- | --- |
| Kick | 36 | A sine that falls from 150 to 45 Hz (`src/swept.rs`) |
| Snare | 38 | Two sines, at 185 and 331 Hz, for the head, and noise above 1.4 kHz for the wires (`src/snare.rs`) |
| Clap | 39 | Noise around 1.1 kHz: three bursts 11 ms apart, then a tail (`src/hand_clap.rs`) |
| Closed hat | 42 | Six square waves that aren't in tune with each other, and a little noise, above 7 kHz (`src/hat.rs`) |
| Tom | 45 | A sine that falls from 210 to 110 Hz (`src/swept.rs`) |
| Open hat | 46 | As the closed hat, ringing about seven times longer |

## Decisions

- **A drum plays one hit at a time.** A new hit replaces the one that is sounding, and the step between the two is smoothed out over a few milliseconds so it doesn't click. The drums sound over each other.
- **The two hats choke each other,** in about 20 ms, because they are one pair of cymbals.
- **Note-offs do nothing:** a drum rings out by itself. Notes without a drum make no sound. Every MIDI channel plays.
- **Velocity is the level,** in proportion.
- **Each drum has Tune** (12 semitones either way), **Decay** (25% to 400% of its own), **Level and Pan.** Tune moves everything in the drum, its filters too. Tune and Decay count from the next hit, so moving them never bends a sound that is ringing. Pan only turns a side down, so a drum in the middle is at full level on both.
- **The noise is a fixed sequence that starts again on a reset,** and runs on from hit to hit. So hits differ a little, as real ones do, and a bounce is the same every time.
- **Noise is scaled with the sample rate,** or the snare and the clap would be 3 dB quieter at 96 kHz than at 48.
- **Peak levels at full velocity:** the kick at 0 dB, the snare and tom at about -2, the clap at about -3 and the hats at about -8. Several drums at once can go past 0 dB, which the Volume control is for. There is no limiter.
- **The filters are `crates/pedal-blocks`'** (root ADR 0005).

## Considered Options

- **Toms on all six General MIDI tom notes:** one tom has one pitch to set, and its own note, like the other drums. More toms can be added later as drums of their own.
- **A choice of how much velocity changes the level:** left out until someone asks. A host can scale velocities itself.
- **A sequencer, or samples:** the host sends the notes, and Open Pad Sampler plays samples (ADR 0003).

## Consequences

- No latency, no lookahead and no oversampling. The hats' squares are band-limited, so their overtones don't fold back.
- `src/voice/tests.rs` measures each drum's pitch, brightness, length, level and choke, and `src/tests.rs` the notes, their timing and the controls on a simulated host.
- The sounds were set by measuring, not by ear. They need a listening check before a first release. `DRUM_EXAMPLES=<folder> cargo test -p drum_synth --lib listening_examples` saves one file per drum and two beats.
- The window has a column for each drum: a pad, with Tune, Decay, Level and Pan under it. The last column has the output's meter and Volume.
- A pad shows the first 0.4 seconds of its drum at full velocity, before Level and Pan, on the same scale as the others. A click plays it, louder higher up, and it lights with the drum's level.
- `process` always asks the host to keep calling it, even in silence. A host that stopped would leave a click on a pad with no sound.
- Still open: presets.
