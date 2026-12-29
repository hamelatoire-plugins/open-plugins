---
status: accepted (built)
---

# An optical response and steady lows, as two switches that are off by default

Two ideas come from Open Bass Pedalboard's tremolo (its ADR 0044). Both are new parameters beside the old ones, so a session, preset or automation lane from before sounds the same, bit for bit (`with_the_new_controls_off_the_sound_is_bit_for_bit_the_old_one`).

**Optical** (`optical`, Direct or Optical in the window) puts a lamp and a photocell between the LFO and the gain. The cell answers light in 10 ms and lets go in 150 ms, so the dips are quick and the swells slow. With the sine it's the pedalboard's optical shape. It works with the other shapes and the auto-pan too.

- The cell is `Photocell` in `crates/pedal-blocks`, which the pedalboard uses as well. Its own swing over the last cycle counts as the full depth, so 4 Hz still reaches the depth that's set. At fast rates it can't follow and the tremolo gets shallower, as a real one does.
- The random shape isn't brought up to the full depth, because each cycle has its own level.
- The cell remembers, unlike the shapes ([ADR 0004](0004-lfo-shapes-smoothing-and-sync.md)). It starts as if the LFO had been running for a while (`Optical::settled`), so the first cycle is like the rest, and the editor draws its curve with the same code.

**Steady lows** (`steady_lows`) holds the band below the Crossover still, so a bass or a low chord stays solid while the top moves. It uses the harmonic mode's crossover ([ADR 0005](0005-harmonic-tremolo-with-a-linkwitz-riley-crossover.md)). At 250 Hz, the pedalboard's setting, a low E and its octave move by less than 0.15 dB while 2 kHz dips by the full 8 dB (`steady_lows_hold_the_bass_and_move_the_top`). With Harmonic on as well, the lows hold still and the highs keep the harmonic mode's opposite phase.

## Considered Options

- **Optical as a seventh shape,** as in the pedalboard. A VST3 host records a choice as a fraction of its list, so a longer list would turn an old automation lane's "saw up" into "saw down". A switch leaves the list alone.
- **One Lows choice of Pulse, Steady or Opposite,** as in the pedalboard. Opposite is the Harmonic switch here, which has to stay.
- **A fixed 250 Hz split for the steady lows:** right for a bass, but this plugin is for any instrument, and a second crossover under the harmonic mode's would need its phase matched.

## Consequences

- With Steady lows on, depth 0 is no longer bit-transparent, as with the harmonic mode.
- The Crossover's default stays 800 Hz, which is high for a bass. The Steady Bass preset sets 250 Hz.
- The window is 60 points wider, for the Direct and Optical buttons and the wider band switches.
- The photocell's times are a model, not measured from a real unit, and haven't been judged by ear.
