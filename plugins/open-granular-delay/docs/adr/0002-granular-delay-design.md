---
status: accepted (built)
---

# A granular delay for bass

Open Granular Delay is a delay that doesn't repeat the sound. It keeps a buffer of the input and plays it back as many small overlapping grains, 80 to 400 ms each, read from scattered positions in the buffer and optionally pitched. Textures come from the density, the grain size and the spread. It's a new effect, not a port, and it follows the family's stack ([ADR 0001](0001-rust-and-nice-plug.md)). The engine is `src/grains.rs`.

## Voicing for bass

The grain rules keep the low end solid, which is the point of the family:

- **Grain length is at least 80 ms**, two periods of 25 Hz. A shorter grain can't hold a whole bass cycle, so its overlap sums to a rattle or a dropout on the low notes.
- **Each grain lines up with the one before.** It starts up to 20 ms from where it was going to, where the buffer looks most like what the last grain is about to play. Otherwise two grains of a low note meet at any phase and cancel. Half a period of 25 Hz either way is enough for any note down to 25 Hz. It compares 40 ms of a copy of the buffer, low-passed at 800 Hz and kept at about 3 kHz, so it costs little.
- **A lined-up delay still arrives.** A grain that just carries on the last one moves 0.25 ms towards the delay asked for, so after a small turn of Delay the grains settle exactly there.
- **The fades are raised cosines as long as the overlap with the next grain,** between 20 ms and half a grain, so two neighbours sum to 1. From an overlap of two the grain is all fade, a Hann window. Every grain opens and closes at zero, so none clicks.
- **The grains are averaged, not added up:** their sum is divided by the sum of their windows. It's never louder than what it reads, at any density and while the controls move.
- **The level is made up at the output.** Many different grains average to less than each of them, by about 10 dB for noise at the densest. A gain compares the power of the grains one by one with the power of their sum, over 50 ms, and makes up the difference, up to 15 dB. It's 1 where the grains agree, and it's outside the feedback.
- **The feedback path has a low cut** (12 dB per octave) so the repeats thin out instead of building a low-frequency mud.
- **A 25 Hz high-pass sits on the wet signal,** 12 dB per octave, which also blocks DC. The dry signal has none: it's never filtered. A note pitched down an octave can fall below 25 Hz, and that is the one place where the wet loses its bottom.
- **Panning stays out of the low end.** It only moves the sound above 150 Hz, and adds to one side what it takes from the other, so the sum of the two channels doesn't change.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| Mix | 0 to 100 % | 0 % | Dry/wet, with the family's law: both at full level at 50 %. At 0 the output is the input, bit for bit (the bypass rule in `AGENTS.md`). |
| Grain | 80 to 400 ms | 150 ms | Length of each grain. |
| Density | 1 to 40 grains/s | 8 | How many grains start each second. Above about 10 they blend into a texture. Where Grain is shorter than the time between two grains, there are gaps. |
| Pitch | -12 to +12 st | 0 | Playback rate of each grain. |
| Spread | 0 to 100 % | 20 % | How far back from the delay each grain may start, at random, up to 0.5 s, and how far from the centre it's panned. At 0 with no pitch, overlapping grains are a clean delay. |
| Feedback | 0 to 90 % | 0 % | Wet signal fed back into the buffer, through the low cut. |
| Tone | 40 to 400 Hz | 80 Hz | The feedback low cut. |
| Delay | 0 to 2 s | 0.25 s | Where the grains read from, behind the input, and never less than one grain. |

A grain takes Grain, Density, Pitch, Spread and Delay when it starts, and keeps them. Turning one changes the next grain, and the fades hide the step. Mix, Feedback and Tone are smoothed.

A later pull request can tempo-sync the delay and density (a grid of beats).

## Feedback

At 90 % and below 100 %, averaging instead of adding is what keeps the loop stable: a trip through the grains adds no energy on average, and the cut only takes some away. The feedback is taken before the panning and the make-up gain, which do add. For peaks, which an average says nothing about, the fed-back signal is untouched up to full scale and bends above it, so it never passes twice full scale.

## Delay, latency and the host

The grains read from the past, at least one grain length behind the input, so the wet signal is a delay rather than a look-ahead. One grain is also just what a grain played an octave up catches up by, so Pitch never moves the delay. The plugin reports **zero latency**, whatever the controls, the rule the pedalboard follows: nothing that's switched may change the reported latency.

## Real-time safety

The grain pool and the buffers are allocated when the plugin activates: 24 grains, where at most 17 sound at once, and 2.72 seconds of stereo buffer. That is the longest delay, the spread, the lining up and what a grain an octave down falls behind. `process` allocates nothing and doesn't lock (`processing_never_allocates`). The random numbers start over on a reset, so a bounce repeats.

## Tests

- `mix_zero_is_bit_transparent`.
- `a_40_hz_sine_never_drops_out` and `a_low_note_keeps_its_level`: within 1 dB, at the defaults and across pitch, spread and density.
- `without_spread_or_pitch_overlapping_grains_are_a_clean_delay`.
- `grains_never_click` and `moving_the_controls_never_clicks`: nothing above 2 kHz comes out of a low sine, to 60 dB below it.
- `feedback_dies_away_at_every_setting` and `a_loud_input_never_runs_away`.
- The conformance test: finite output, no denormals, no allocation, and the same sound at any block size.

They check level, pitch and stability, not how it sounds.

## Plan

1. **Skeleton**: done.
2. **Grain engine, feedback and tone**: done. It needs a listen on a real bass.
3. **Editor**: one stompbox-style panel in the family's style, checked in a host and the standalone at its minimum size.
4. **Installers, site and release**, as for the family's other new plugins.

## Considered options

- **Grains that start on zero crossings.** The first draft of this design, against clicks. The fades already prevent those, and a zero crossing doesn't say where in its cycle a note is once it has harmonics, so the grains would still cancel.
- **A Hann window at every density.** Also the first draft. At the default, 8 grains a second of 150 ms, a Hann window falls to near silence between two grains.
- **Mono grains.** Rejected: a stereo input would lose its sides. Each grain reads both channels, and is panned on top.
- **Tempo-synced grains only.** Rejected for version one: a free grain rate is the texture, and sync can come later as a grid over it.
- **A frequency shifter for the pitch.** Rejected: a shifter moves every partial by the same Hz, which turns a bass's harmonics inharmonic. Grains keep the ratio.
