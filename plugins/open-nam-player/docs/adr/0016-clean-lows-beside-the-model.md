---
status: accepted (built)
---

# Clean lows beside the model, off by default

A capture of a guitar rig, or one driven hard, loses or muddies a bass's lowest notes. **Clean Lows** (`clean_lows`) splits the sound at a crossover (`clean_lows_hz`, 50 to 500 Hz, 150 Hz by default): what's below it skips the model and is added back clean, and the model plays the rest. It comes from the NAM Amp pedal in Open Bass Pedalboard (its ADR 0047), with three differences:

- **It's a switch, off by default.** The pedal's is always on. Here a session, preset or automation lane from before sounds the same, bit for bit (`with_the_clean_lows_off_the_sound_is_bit_for_bit_the_old_one`).
- **The split is `CleanLows` in `crates/crossover`,** a fourth-order Linkwitz-Riley crossover. Its two bands are in phase at every frequency and add up flat, so an uncoloured model gives the input's level back (`the_clean_lows_line_up_with_the_model_with_and_without_resampling`). The pedal subtracts the lows from the input instead. That leaves the rest 3.5 dB too loud at the crossover, in the opposite phase to the lows, and a model that changes its level breaks the balance.
- **The crossover goes from 50 to 500 Hz,** not 80 to 200, since the plugin isn't only for bass.

## In the signal path

The split comes after Input and the gate, and the two parts meet again right after the model, before the 10 Hz high-pass, the tone controls and the cabinet ([ADR 0005](0005-gate-before-the-model-tone-after.md)). So the gate, the tone and the cabinet work on the whole sound, and the lows take the level Normalize gives the model, as in the pedal.

A model that's resampled is late ([ADR 0004](0004-the-model-runs-at-its-own-rate.md)). Each `ModelEngine` holds a delay line as long as its own latency for what skips it (`delay_block`), so while two models crossfade each one's lows are in step with it. The clean lows add no latency of their own.

## The capture's level

The trainer can write the level a capture was made at, in dBu, into the file (`input_level_dbu`). The window shows it under the level meters, as "0 dBFS in = 12.2 dBu". It's only shown: setting Input from it would change every saved session, and needs the user's interface's level, which the plugin can't know.

## Considered Options

- **A Clean knob that mixes the whole dry sound in:** the pedal had one. It also brings back the dry top, which fights the capture's.
- **The lows straight to the output,** past the tone and the cabinet: Bass would then stop working on the bass.
- **A level knob for the lows:** the pedal does without. Input and Normalize move the lows and the model together, so a capture that's much louder or quieter than its input can't be balanced against its lows. It can be added as a new parameter if listening asks for it.

## Consequences

- With Clean Lows on, the sound's phase turns around the crossover, as with any such split.
- A real amp shifts the phase of its lowest notes, and a capture can come out upside down. Its own sound near the crossover then partly cancels against the clean lows. Moving the crossover helps, but not with an inverted capture.
- It has been measured on made-up models only, not heard with a real capture and a bass.
