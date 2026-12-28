# Chord generator: design note

Status: skeleton building, with the chord core and the MIDI routing tested. The editor, the
packaging and the website come after the first pull request.

## What it does

A MIDI effect that takes the notes played into it and sends a chord out on one MIDI channel.

- **Root:** the lowest key held, across all channels (ADR 0003). Other keys held are ignored.
- **Quality:** the chord shape: Major, Minor, Dominant 7, Major 7, Minor 7, Sus 2, Sus 4 and
  Power 5. A shape's intervals are in `src/chord.rs`.
- **Inversion:** 0 to 2. Each step moves the lowest note up an octave, so 1 puts the root on
  top and 2 puts the fifth on top (for a triad).
- **Octave:** -2 to +2, moving the whole chord.
- **Channel:** the MIDI channel the chord goes out on.
- **MIDI thru:** off by default. When on, incoming MIDI also goes out, so the bass note sounds
  with its chord.
- **Bypass:** the chord stops and incoming MIDI passes straight through.
- **Velocity:** the chord plays at the root's velocity, so a soft bass note gives a soft chord.

Every chord note is tracked until its note-off, and the chord is released on any change, so
nothing hangs (ADR 0004). The plugin reports no latency and touches no audio (ADR 0005).

## Why this and not more

The first version is one chord from one root, with the controls a bass player reaches for. The
parts left out, in order of how much they'd add:

1. **An editor** with a keyboard display showing the root and the notes sounding. Parameters
   work in the host without it, so the skeleton ships without one.
2. **Voicing choices:** open and close voicings, and a spread that keeps the notes low enough
   for a bass synth. Inversion and octave cover the basics first.
3. **Chord sets:** a key and scale, so a root that isn't in the scale snaps to the nearest chord
   in it. This is the most useful next step for a player who wants to stay in key.
4. **Rhythm:** strumming or arpeggiating the chord. That is closer to the step sequencer, and
   would reuse its timing (see `open-step-sequencer`, which is locked to the song position).

## Decisions

- **Name:** Open Chord Generator, in the family's `open-*` pattern. CLAP id
  `com.hamelatoire.chord-generator`, VST3 class id `HamelatoireChGen`, AU subtype `Cgen` under
  manufacturer `Hmlt`, and a new Windows `AppId`. None of these may change once released.
- **Stack:** Rust, nice-plug (the same commit as the sibling plugins) and GPL-3.0-or-later. The
  editor, when it comes, uses egui like the others.
- **Parameters** are in `ChordGeneratorParams`; a new control goes there, in its `Default`, and
  in `chord.rs` if it changes the notes.

## Where it sits in the family

The sibling MIDI plugins are `open-step-sequencer` (the same transport and note tracking) and
`open-pitch-to-midi`. The chord generator reuses the sequencer's packaging: the Windows
installer, the macOS package, the Audio Unit through clap-wrapper and the Linux packages. The
shared scripts in the root `packaging/` build them from `packaging.toml` (root ADR 0015); the
sequencer's ADRs 0011 to 0015 record why each one is the way it is.

## Open questions

- Should the root come from its own MIDI channel, so a track can send the bass and the chord source on separate channels? Not in the first version.
