---
status: proposed
---

# A standalone auto gain, ported from the pedalboard

The bass pedalboard's auto gain (ADR 0022 there, with the measure and speed settled by ADR 0050 there) keeps the board's output as loud as the bass going in. As a plugin of its own it has to see the signal twice: once before the effects, and once after. A plugin gets one input, so this one takes its main input as the signal after the effects and a sidechain input as the same signal before them.

## Decisions

- **The law is copied unchanged** from `src/auto_gain.rs` in Open Bass Pedalboard: flat RMS, a 200 ms quick window, a 400 ms slow window, a 250 ms follow, a cut of 24 dB a second, a boost of 6 dB a second, a range of ±18 dB, and the gating (hold while not playing, on a mute, and on a fast fall). A fix goes there too.
- **Sidechain as the dry reference.** The sidechain's channel count must match the main input. Without one, the gain stays at unity and the signal passes through unchanged. A host that sends nothing to the sidechain gets a bit-exact bypass.
- **Zero latency.** The law is causal and adds no delay.
- **One switch** (`on`). It is the only parameter until the port is listened to on a real bass.

## Open questions before this is `accepted`

- Whether the sidechain approach is what a user wants, or whether the plugin should instead sit on a split board in the pedalboard. Hosts route a sidechain differently, so a plugin with it needs a listen in a DAW.
- The pedalboard's editor readout (the gain it is applying) is not ported yet. It needs an editor, which this skeleton does not have.
- The name of the VST3 class and the CLAP id are placeholders until the first release. Renaming one breaks saved sessions, so set them before any release.
