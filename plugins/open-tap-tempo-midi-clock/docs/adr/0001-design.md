---
status: proposed
---

# Tap a tempo and send it as MIDI clock

## Context

A tempo-less host, a standalone synth or a drum machine often needs a tempo that a player taps
in by hand. This plugin takes taps from the player and sends MIDI clock (24 pulses per quarter
note, with start and stop) so that devices follow it. It is the next tool in the
hamelatoire-plugins backlog, copied in shape from the sibling plugins (nice-plug, egui, GPL-3.0).

## Decisions

1. **Tap maths is pure.** `src/tap.rs` turns tap times into BPM: the mean interval over the last
   4 intervals, a gap over 2 s starts a new count, and tempos outside 30 to 300 BPM are ignored.
   It allocates nothing after construction, so it's safe on the audio thread.
2. **Clock timing is pure.** `src/clock.rs` works out where the 24 pulses per quarter fall in a
   block, from a running next-pulse position, so the pulse times stay steady across blocks.
3. **Taps come from the editor's button and a host tap parameter**, read on the audio thread
   with the sample time, so the tap timing doesn't depend on the GUI's frame rate. (The editor is
   not built in the skeleton.)
4. **Real-time safety** as in the sibling plugins: no allocation in `process`,
   `assert_process_allocs` on.

## Open question: how MIDI clock leaves the plugin

This is the decision that has to be made before the clock is wired. It is not settled here.

- nice-plug's `NoteEvent` (used by the sibling plugins for notes and pitch bend) doesn't carry
  MIDI system real-time messages such as clock (0xF8), start (0xFA) and stop (0xFC). To check
  against the pinned nice-plug revision before relying on it.
- VST3 and CLAP don't have a clock event either. A plugin in a host can't send MIDI clock to
  other devices directly; the usual route is the host's own tempo, which a tap plugin would be
  setting.
- The options:
  - **A. Standalone only**: the standalone app sends MIDI clock on a virtual MIDI port (as
    `open-pitch-to-midi` describes for loopMIDI and the IAC Driver), with a `midir`-style crate
    (check its licence is GPL-compatible). The plugins only set a tempo.
  - **B. Plugin sets the tempo**: a CLAP host tempo or transport override, if the host and
    nice-plug support it. Not confirmed.
  - **C. Plugin sends MIDI notes or CCs** as a clock stand-in (a CC pulse per beat). Works in any
    host but isn't MIDI clock.

Recommendation: **A first**, since it's the only option that really sends MIDI clock, and B/C
only if the user wants the plugin itself to keep a host in step.

## Consequences

- The skeleton in this repo passes audio through and sends no MIDI yet. The tap and clock
  maths are tested (`cargo test --lib`).
- Latency: none. The plugin doesn't delay the audio.
