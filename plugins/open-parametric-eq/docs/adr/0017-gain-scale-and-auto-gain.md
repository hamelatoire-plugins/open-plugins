---
status: accepted (built)
---

# Gain scale multiplies the curve, and auto gain is worked out from it

**Gain scale** multiplies every band's gain and dynamics in dB, from 0 to 200%, so a finished curve can be made gentler or stronger with one control. Each band still stops at ±24 dB.

**Auto gain** puts back the loudness the curve adds or takes, so a boost isn't preferred for being louder. It's worked out from the curve and not measured from the sound: the mean of the curve's power at 24 frequencies from 40 Hz to 16 kHz, evenly spaced in octaves, which is what the curve does to pink noise. It turns up or down by 12 dB at most.

## Considered Options

- **Measuring the loudness before and after:** right for any sound, but it moves while the music plays, so it pumps, and the same settings sound different from one play to the next.
- **Doing it once, by setting the output gain:** predictable, but it has to be pressed again after each change.

## Consequences

- It's an estimate. On a sound with little energy where the curve works, it corrects too much.
- A band on Left or Right counts for half and one on Side for nothing, as if the sound were mostly in the middle.
- A band's dynamics don't count, or auto gain would undo them.
- Cuts, notches and band-passes have no gain to scale, so gain scale leaves them alone.
- A preset sets gain scale back to 100%, because it's part of the curve, and leaves auto gain where it is, like the output gain ([ADR 0011](0011-factory-presets.md)).
- `scale` and `auto_gain` are saved identities.
