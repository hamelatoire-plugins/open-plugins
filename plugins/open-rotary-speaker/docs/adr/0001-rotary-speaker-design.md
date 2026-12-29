---
status: accepted (built)
---

# A rotary speaker for bass: horn and bass rotor, crossover at 250 Hz

A rotary speaker (a cabinet with a turning horn and rotor) moves its sound around: a horn rotates above a crossover and a bass rotor below it, so the sound swings in level and pitch. Guitarists use it for organ and guitar. For bass the risk is the low end: the bass rotor and the horn's Doppler shift can smear the fundamental, and a bass guitar's body lives under 250 Hz.

It hasn't been listened to on a real bass yet, only measured on test tones. That's due before the first release, which makes its parameters permanent.

## Decisions

- **Crossover at 250 Hz by default, 120 to 800 Hz.** A real rotary cabinet splits near 800 Hz, which would send most of a bass's fundamental and its first harmonics to the rotor. At 250 Hz everything below is the bass rotor's band; the horn takes the attack and the upper harmonics, where the swing reads as the rotary sound.
- **The lows are never delayed.** The horn's Doppler delay runs only on the high band. The low band passes through the crossover and the bass rotor's gentle amplitude swing and nothing else, so the fundamental keeps its level. The test `the_bass_below_the_crossover_is_not_swung_when_the_drum_is_off` holds that to half a dB at 60 Hz. The crossover does turn its phase.
- **Bass rotor depth defaults to 15%.** On a real cabinet the bass rotor is a strong effect. For bass it's a colour, so it starts small and is turned up by ear on a real bass.
- **Fourth-order Linkwitz-Riley crossover.** Two Butterworth biquads per side in series. Its bands sum to unit magnitude, so the crossover costs no loudness (test `the_crossover_adds_back_to_an_all_pass`). Each biquad is cleared once both its states are below 1e-20 (-400 dB), so silence in ends as exact silence out, not as subnormal samples (test `a_silent_tail_decays_to_zero_not_to_subnormals`).
- **Every knob glides to its new value over 30 ms,** so turning one doesn't click. The crossover's filters are redesigned at each step of the glide and keep the sound already in them: clearing them clicks (test `turning_a_knob_glides_instead_of_clicking`).
- **Inertia: the horn spins up in about 1.2 s, the bass rotor in about 2.5 s,** each a one-pole ramp toward its target. The bass rotor turns at 0.7 of the horn's speed. Slow is 0.8 Hz (chorale), Fast 6.5 Hz (tremolo), Stop is 0.
- **Horn: amplitude and Doppler, one position per channel, opposite each other.** Level swings by up to half the horn depth; the delay swings by up to 0.8 ms (Doppler), around a 2.5 ms base.
- **Mix at 0 is the input bit for bit, and latency is zero.** Like the other pedals (ADR 0003 in Open Bass Pedalboard): nothing adds delay the host has to compensate.
- **Nothing allocates in `process`.** The delay lines are made in `Rotary::new`, which runs in `activate`.

## Options turned down

- **A 800 Hz crossover, as on a real cabinet.** It would be authentic and would move the fundamental of most bass notes to the rotor. Rejected for the low end.
- **Modelling the cabinet's mic and drum physically.** Too much for a first version. The horn and bass rotor as level and delay modulations give most of the sound.
- **Two sets of crossover filters, faded from one to the other when it moves.** One set that glides doesn't click and costs half as much.

## Consequences

- Hosts save the parameter ids `speed`, `horn`, `drum`, `crossover`, `mix` and `output`, and the speed enum's ids `stop`, `slow`, `fast`. Renaming one breaks every saved session, so new controls are added beside them.
- The VST3 and CLAP ids (`com.hamelatoire.rotary-speaker`, `HamelatoireRotry`) are permanent once released, and so are the Audio Unit codes, the installer `AppId` and the package names in `packaging.toml`.
- To settle by ear on a real bass: the default depths and crossover, and how fast the rotors change speed.
- Not built: factory presets.
