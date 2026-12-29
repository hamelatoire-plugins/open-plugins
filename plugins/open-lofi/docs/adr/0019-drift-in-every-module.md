---
status: accepted (built)
---

# Every module has a Drift knob, which moves its own settings at random

Nothing in worn gear holds still, but only Wobble and Wear moved. Saturate, Degrade, Noise, Tone and Space now each have one **Drift** knob, from 0 to 100%. It makes the module's own settings wander slowly around where the knobs are. At 100%, either way:

| Module | What wanders | How far | New places a second |
| --- | --- | --- | --- |
| Saturate | the drive | 9 dB | 0.7 |
| Degrade | the bits | 2 bits | 0.8 |
| | the rate | an octave | 0.5 |
| Noise | the density | an octave of the knob, so a quarter to about four times the crackles | 1.1 |
| | the hiss | 6 dB | 0.6 |
| | the hum | 6 dB | 0.4 |
| Tone | the low cut | 0.7 octaves | 0.35 |
| | the high cut | an octave | 0.45 |
| Space | the room's level and its decay, together | 4 dB and 0.8 octaves | 0.3 |
| | the room's tone | an octave | 0.4 |

Each value glides from one random point to the next, with no corners and no rhythm. It's the same glide as the wobble's drift (`SmoothRandom`).

**Wobble and Wear get nothing new.** Wobble's Drift is this control already ([ADR 0005](0005-wobble-through-a-modulated-delay-line.md)), and Wear is nothing but random movement, with a Drift of its own ([ADR 0018](0018-volume-wear-and-dropouts.md)). So all seven modules have a knob called Drift.

**A setting never leaves its knob's range.** With the hiss at 100% it only drifts down, and a hum at 0% stays silent. The drift can't reach a sound the knobs can't.

**It moves settings, not sound.** The engine passes each module `drifted` settings and the module does what it always did. So the amount and the Lo-fi macro scale the drift with everything else ([ADR 0004](0004-amounts-and-the-lofi-macro.md)), and a module that's off or at zero amount is still skipped. The displays use the same `drifted` functions, so they move with the sound.

**Both channels move together,** so the stereo image holds still. Each value has a random source of its own, so the modules don't move in step.

**The random sources start from fixed seeds** whenever the host resets the plugin, as the wear's do, and each starts at the knob's own setting.

**The default is 0%,** which leaves the settings exactly as they were, so projects and presets saved before the drifts, which have no value for them, sound the same. The parameters are `sat_drift`, `deg_drift`, `noise_drift`, `tone_drift` and `space_drift`, permanent like every other (root ADR 0010). The first five factory presets don't use them; later ones do ([ADR 0010](0010-factory-presets-in-the-editor.md)).

## Considered Options

- **One Drift knob for the whole plugin:** simpler, but it couldn't make the noise restless and keep the tone still. The macro already scales everything at once.
- **A speed knob beside each Drift:** more sounds, but the task was one control each. A speed can be added beside it later.
- **Moving each module's amount instead of its settings:** the same few lines for every module, but they would all sound like something fading in and out.
- **A default above 0%:** the movement would be there from the start, but older projects would change. A preset can do it instead.
- **Channels that drift apart:** wider, but two different high cuts pull the image from side to side. Wear with its Link off does that already.

## Consequences

- The level moves a little with Saturate's drift: quiet signals by about half the change in drive, loud ones by less.
- Changing the seeds, depths or speeds changes how saved projects sound.
- A module whose drift is up recalculates its filters or gains on every sample. Tone already did.
