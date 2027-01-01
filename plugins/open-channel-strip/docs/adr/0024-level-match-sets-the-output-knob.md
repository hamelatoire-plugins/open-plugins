---
status: accepted (built)
---

# The level match is a button that sets Output

**MATCH LEVEL, under the meters, sets the Output knob so the strip is as loud as the sound going into it. Above it, the window says how much louder or quieter the strip makes the sound now.** Bypassing the strip in the host then compares the tone alone: the louder of two sounds tends to seem better. Without it, that takes a loudness meter after the strip and a pass for each side.

- **Loudness is K-weighted** (`crates/k-weighting`), over the last ten 0.4 s readings, so 4 s of sound. It answers after three.
- **The input is measured before Trim,** since that is what the host's bypass plays. The output is measured after everything, with the Output gain taken back out, so turning the knob doesn't change the answer.
- **A reading whose input is under -60 LUFS isn't counted,** so a pause keeps the last answer. A strip that lets nothing through has none.
- **It is one knob move through the host,** so it can be undone and is saved as any Output setting. There is no new parameter, and the sound changes only when the button is pressed.
- **It listens only while the window is open,** and starts afresh when the window opens.

## Considered Options

- **Gain that follows the loudness all the time,** as Open Auto Gain does: it moves while the track plays and undoes some of what the gate and compressor do, and its switch would be a saved parameter.
- **Working it out from the settings,** as Open Parametric EQ's auto gain does: that suits curves, but what a compressor and a gate take away depends on the sound.
- **A bypass in the strip:** every host has one.

## Consequences

- After a setting changes, the answer needs 4 s of sound to catch up. Pressing the button sooner matches a mix of the old sound and the new.
- It matches the passage it heard. A quiet verse and a loud chorus can need different settings.
- The match goes no further than the Output knob's ±24 dB.
