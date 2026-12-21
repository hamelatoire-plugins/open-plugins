---
status: proposed
---

# A granular delay for bass

Open Granular Delay is a delay that doesn't repeat the sound. It keeps a short buffer of the input and plays it back as many small overlapping grains, each a few tens to a few hundreds of milliseconds, read from jittered positions in the buffer and optionally pitched. Textures come from the density, the grain size and the spread. It's a new effect, not a port, and it follows the family's stack ([ADR 0001](0001-rust-and-nice-plug.md)).

## Voicing for bass

The grain rules keep the low end solid, which is the point of the family:

- **Grain length is at least 80 ms**, two periods of 25 Hz. A shorter grain can't hold a whole bass cycle, so its overlap sums to a rattle or a dropout on the low notes. The grain-size control's range is 80 to 400 ms.
- **Grains start on zero crossings** of the buffer, where the window opens, so a grain doesn't click when it starts or stops.
- **Overlapping grains use a Hann window** whose overlap sums to a constant, so the level stays steady at any density.
- **The feedback path has a low cut** (40 to 400 Hz, default 80 Hz) so the repeats thin out instead of building a low-frequency mud, and a DC-blocking high-pass sits on the wet signal.
- **The pitch control is in semitones, up or down an octave** (-12 to +12). Pitching a grain up doesn't add low end; pitching it down a whole octave is the one place a grain's period can drop below 25 Hz, so the wet path gets the same 25 Hz high-pass as the dry path.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| Mix | 0 to 100 % | 0 % | Dry/wet. At 0 the output is the input, bit for bit (the bypass rule in AGENTS.md). |
| Grain | 80 to 400 ms | 150 ms | Length of each grain. |
| Density | 1 to 40 grains/s | 8 | How many grains start each second. Above about 10 they blend into a texture. |
| Pitch | -12 to +12 st | 0 | Playback rate of each grain. |
| Spread | 0 to 100 % | 20 % | How far back in the buffer a grain may start, and how much each start jitters. |
| Feedback | 0 to 90 % | 0 % | Wet output fed back into the buffer, through the low cut. Capped below 1 so it can't run away. |
| Tone | 40 to 400 Hz | 80 Hz | The feedback low cut. |
| Delay | 0 to 2 s | 0.25 s | Where the grains read from, behind the write head. |

A later pull request can tempo-sync the delay and density (a grid of beats) once the grain engine is in.

## Delay, latency and the host

The grains read from the past, at least one grain length behind the write head, so the wet signal is a delay rather than a look-ahead. The plugin reports **zero latency**, which stays true when a footswitch or a control changes, the rule the pedalboard follows: nothing that's switched may change the reported latency.

## Real-time safety

The grain pool and the buffer are allocated when the plugin activates: 64 grains and two seconds of stereo buffer, sized from the sample rate. `process` allocates nothing and doesn't lock, and the test `processing_never_allocates` checks it. Parameters are read once per block.

## Tests the design needs

- Mix at 0 is bit-exact with the input.
- A 40 Hz sine through the wet path keeps its level within 1 dB at the default grain size (no dropout on the low end).
- Density 1 through 40 and extreme pitch, spread and feedback produce no NaN or denormals.
- The reported latency is zero with every control at its extremes.

## Plan

1. **Skeleton** (this pull request): the crate, the parameters, bit-exact pass-through, builds as VST3, CLAP and the standalone.
2. **Grain engine**: the buffer, the grain pool, the windows, pitch and spread, with the tests above.
3. **Feedback and tone**: the feedback path and its low cut.
4. **Editor**: one stompbox-style panel in the family's style, checked in a host and the standalone at its minimum size.
5. **Installers, site and release**: the Windows, macOS and Linux installers, the bundle, and the release workflow, copied from the family's other plugins.

Step 2 onwards each need a listen on a real bass; the tests check level, pitch and stability, not how it sounds.

## Considered options

- **Mono grains with a stereo spread.** Each grain picks a pan. Chosen: it keeps the low end centred and mono-compatible, and the spread still makes the texture wide.
- **Tempo-synced grains only.** Rejected for version one: a free grain rate is the texture, and sync can come later as a grid over it.
- **A frequency shifter for the pitch.** Rejected: a shifter moves every partial by the same Hz, which turns a bass's harmonics inharmonic. Grains keep the ratio.
