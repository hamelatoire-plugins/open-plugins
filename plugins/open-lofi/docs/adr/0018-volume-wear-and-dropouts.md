---
status: accepted (built)
---

# Volume wear is a module of its own that only turns down

On worn tape the level isn't steady: the coating is uneven, the tape lifts off the head, and bits of it are missing. Wear does this with three random losses, added up in dB. At full amount:

- **Drift:** a slow change of up to 8 dB, picking a new level 0.8 times a second.
- **Flutter:** a faster tremble of up to 5 dB, picking a new level 13 times a second.
- **Dropouts:** short drops of 10 to 36 dB, lasting 0.04 to 0.27 s with their fall and rise. The knob sets how often they come, not how deep they are: at full, 0.4 s apart on average, and at 30%, about 4 s. The time between them is random, so they have no rhythm.

The amount scales all three in dB, and the Lo-fi macro scales the amount ([ADR 0004](0004-amounts-and-the-lofi-macro.md)).

**It only turns down.** The losses are never below 0 dB, so Wear can't clip and never makes the output louder than it was without it. With its three knobs at zero it changes no bit.

**Link** makes both channels use the left's losses. Off, each channel has its own random source. Changing it fades over 50 ms.

**It comes after Saturate and before Degrade and Noise** ([ADR 0003](0003-module-chain-and-fixed-latency.md)). The tape is worn when it's played back, so a drop doesn't change how hard the signal hits the saturation, and the hiss and crackle carry on through it.

**The random sources start from fixed seeds** whenever the host resets the plugin, so the same settings give the same wear from there.

**It's switched off by default**, so a project or a preset saved before it, which has no value for it, sounds the same. Its six parameters are `wear_on`, `wear_amt`, `wear_drift`, `wear_flutter`, `dropouts` and `wear_link`, permanent like every other (root ADR 0010). Its knobs have audible defaults, so switching it on does something. The first five factory presets don't use it; later ones do ([ADR 0010](0010-factory-presets-in-the-editor.md)).

The window has seven modules and the Global panel in two rows of four, in the order the signal meets them. Its size is unchanged, so the window of a saved project still fits.

## Considered Options

- **More knobs in Wobble:** wow and flutter belong together with wear on a tape, but Wobble's stereo knob, amount and switch are about pitch, and a tape with steady pitch and worn level would have been impossible.
- **Level changes up and down around the input's:** the average level stays the same, but peaks go over the input's and can clip.
- **A stereo knob, as Wobble has:** halfway, each dropout of the right channel would also be heard, more shallowly, with the left's, which doubles the dropouts instead of making them half as different.
- **Dropouts that also lose their highs,** as when the tape lifts off the head: closer to the real thing, but this step is about volume. It can be added beside this with a parameter of its own.
- **A new random run every time:** more lifelike, but an export would differ from what was heard.

## Consequences

- With the module on, the average level falls by a few dB. The output knob makes up for it.
- Changing the seeds, depths or speeds changes how saved projects sound.
