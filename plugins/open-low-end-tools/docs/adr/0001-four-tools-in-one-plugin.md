---
status: accepted (built)
---

# Four low-end tools in one plugin

**A rumble filter, a sub an octave below the note, harmonics for small speakers and a mono low end, in that order. Each has its own switch, all off at first. With all four off, the output is the input bit for bit. None adds latency.**

They come from the research in Open Bass Pedalboard's [ADR 0064](../../../open-bass-pedalboard/docs/adr/0064-low-end-tools.md). The pedalboard has three of them as plain switches. Here each has its own settings, and the sub, which that ADR left out because its prototype clicked and lost chords, is built without those faults.

## The order

1. **The rumble filter first,** so the sub follows the note and not the rumble, and the filter doesn't take away the sub that's just been added. With rumble at 8 Hz twice as loud as the note, the sub keeps to within 50 cents. The pedalboard filters last, to catch what its octaver makes. Here the sub's knob does that.
2. **The sub and the harmonics,** both made from the middle of the two channels and added to both, so they are mono.
3. **The mono sum last,** so it covers everything. Only ADR 0003's final low cut comes after it.

## The tools

**Rumble filter:** a Butterworth high-pass at 15 to 40 Hz, 12 or 24 dB an octave. The default, 12 dB at 20 Hz, is the pedalboard's: 0.7 dB off a low B (30.87 Hz) and 6.2 dB off 15 Hz. It runs in `f64`, because at 192 kHz the shared `f32` biquads can't hold a cutoff this low.

**Sub:** a sine an octave below, from 24 dB under the note's fundamental to 12 dB over it. The note is found by the octaver's tracker, moved to `crates/pedal-blocks` as `NoteTracker`. In front of it, two low-passes at 60 Hz tilt the sound towards its lowest note, and their known loss is undone when the level is measured. The sine is never restarted while it sounds. At each cycle its speed is trimmed to make up a fifth of its phase error.

| | The prototype (ADR 0064) | Here |
|---|---:|---:|
| Off by more than 50 cents, plucked E1 | 0% | 0%, 8 cents at worst |
| The same, on an E1 and B1 chord | 100% | 0%, 20 cents at worst |
| Third harmonic, E1 | 18% | 0.1% |
| Largest step beside a clean sine's | 4 to 30 times | under 1.6 times |

The sub needs two cycles to be sure of a note: it's at half its level 46 ms after an E1 starts, and 39 ms after an A1. In a run of 16th notes at 120 BPM, about half its cycles are within 50 cents. It's for held notes.

**Harmonics:** the pedalboard's, sines at 2, 3 and 4 times the note, at 0.5, 0.33 and 0.25 of its fundamental at 0 dB. Above 150 Hz, which stands for a small speaker, they add 12 dB to a pure 41 Hz tone but only 3 dB to a plucked E1, which has harmonics of its own. They are for a sub-heavy sound more than a bright one. [ADR 0003](0003-harmonics-from-the-whole-low-end.md) adds a second kind, made from the whole low end.

**Mono low end:** a Linkwitz-Riley split at 40 to 300 Hz, from `crates/crossover`. The low band becomes the mean of the channels and the high band is left alone. The bands sum flat to within 0.02 dB. The window shows how much of the low end the sum cancels, since out-of-phase channels lose it all.

## Considered Options

- **The frame-based pitch detector,** `crates/pitch-detect`: steadier on odd sounds, but it needs a frame of several cycles before its first answer, which is late for a sub.
- **A sub at the note itself:** it would add to or cancel the fundamental by its phase, so its level would mean nothing.
- **A second sub, two octaves down:** 10 Hz for a low E, which nothing plays.
- **An output level:** each added sound has its level already, and at anything but 0 dB the plugin wouldn't be a bypass with its tools off.
- **The tracker of the pedalboard's small-speaker switch:** it's a third, simpler one. It stays in the pedalboard, where changing it would change saved sounds.

## Consequences

- The pedalboard's and Open Octaver's octavers now use `NoteTracker` from the shared crate. Both render what they rendered before, bit for bit.
- `NoteTracker::restart` is new and used only here. Without it, a leap up of about ten semitones or more, with no gap, stops the tracker: this plugin restarts it, and the octavers still have the fault.
- The mono crossover turns the phase around its frequency, as any without latency does. The levels don't change.
- Everything above is measured on made-up signals. Nobody has listened to it yet.
