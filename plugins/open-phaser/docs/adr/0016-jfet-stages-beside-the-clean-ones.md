---
status: accepted (built)
---

# JFET stages beside the clean ones

A new parameter, `character`, chooses what the all-pass stages are made of: **Clean** (the default, `clean`) or **JFET** (`jfet`). A session or preset from before it loads as Clean, whose output is bit for bit what it was (`clean_is_bit_for_bit_the_sound_from_before_the_jfet_stages`).

The JFET stage comes from Open Bass Pedalboard's phaser (its ADR 0033), and both use `Jfet` in `crates/pedal-blocks`. Each stage's input goes through a slightly lopsided `tanh`, so a loud signal gets even and odd harmonics that grow with the level and with the number of stages. A 165 Hz note at -12 dBFS through four stages has its second harmonic about 29 dB down (`the_jfet_stages_add_harmonics_that_grow_with_the_level`).

Three things differ from the pedalboard:

- **The feedback has no delay here either** ([ADR 0003](0003-tpt-all-pass-chain-with-zero-delay-feedback.md)). The pedalboard feeds back the last sample. Here it's what the ideal stages would give in the same sample, rounded off by the pedalboard's curve. So quiet sounds get the notches and peaks the editor draws (`quiet_sounds_get_the_drawn_response_from_the_jfet_stages_too`), and loud notes can't build up.
- **The stages' offset is taken off.** The lopsided curve leaves a small constant offset at each stage, and up to twelve of them add up. The wet signal and the feedback lose everything below 3 Hz, which turns the phase of the lowest notes by a few degrees.
- **The whole signal is phased,** with no crossover at 120 Hz. That is what this phaser does already.

Switching crossfades over 20 ms, as a change of stage count does.

## Considered Options

- **JFET as the default,** as in the pedalboard: it would change every saved session.
- **Oversampling the stages:** less aliasing on loud, bright sounds, but it needs latency, which the phaser doesn't have.
- **A drive knob:** more to set, and the level going in already does it.

## Consequences

- JFET depends on the input's level: a hot signal through twelve stages is plainly distorted.
- Loud, high notes alias a little.
- The editor's response is the one for quiet sounds.
- The sound has been checked by tests and measurements only. It still needs a listen on real material before release.
