---
status: accepted for the first version
---

# 0001: A simple polysynth, first version

Later items are marked as such.

## Context

The backlog item "New plugin: Polysynth" asks for a simple polysynth. Its neighbours are the pad sampler (ADR 0001 there: Rust, nice-plug and egui) and the other open-* plugins, which share one build, packaging and release pattern. This repo starts from the pad sampler's scaffolding: the workspace, the `xtask` bundler, the GPL-3.0 licence and the release labels. The synth itself is new.

## Decision

An eight-voice subtractive synth, MIDI in, stereo out, as a VST3 and CLAP plugin, with an AU on macOS later (see Consequences).

### Signal path

1. **Oscillator**, one of three waveforms: sine, saw, square. The saw and square use PolyBLEP so they don't alias badly.
2. **Filter**: a resonant state-variable low-pass in the zero-delay (TPT) form, which stays stable as the cutoff moves.
3. **Envelope**: an ADSR per voice that shapes the amplitude, with linear segments. A release always takes at least 5 ms, so a note never stops with a click.
4. **Output**: the voices are summed and divided by the voice count, then a smoothed volume.

### Voices and polyphony

- Eight voices, fixed (see the voice count under Alternatives).
- A note already sounding restarts its voice, so a repeated note never doubles.
- When all voices are busy, a releasing voice (the quietest first) is taken over; otherwise the oldest.

### Parameters

`waveform`, `attack`, `decay`, `sustain`, `release`, `cutoff`, `resonance`, `volume`. Every ID is new and permanent from the first release (see Consequences).

### Out of scope for the first version

- An editor. The skeleton has no window (`type Editor = ()`), so the host's generic controls are the only interface until the editor PR.
- Unison, detune, a second oscillator, pitch bend, mod wheel, LFOs, presets and a sustain pedal. Each would be a later ADR or a parameter added at the end.
- Polyphonic aftertouch and MPE.

## Consequences

- **Real-time safe `process`:** nothing in `process` or the voice code allocates, and there are no locks on the audio thread. `assert_process_allocs` (nice-plug's feature) keeps this checked in debug builds.
- **Saved identities are permanent** once a version is released: parameter `#[id]`s, `CLAP_ID`, the VST3 class ID and, when it arrives, the AU codes. Add new ones beside the old, never rename.
- **No latency.** The synth reports none, so the host never has to compensate. Keep it that way: a new effect that adds latency needs its own ADR.
- **The AU** (Audio Unit, macOS) comes with the same CMake and AU wrapper the pad sampler uses (its ADR 0013). It is not in the skeleton.
- **Installer and CI** are copied from the pad sampler in a later PR (its `installer/` and `build.yml`), so the release job and the ruleset's check names match the other plugins.

## Alternatives considered

- **Build the synth on the pedalboard's bass synth.** Rejected: that is a bass-voiced monophonic instrument inside a board, with its own tracking (ADR 0034 there). A general polysynth needs eight voices and a different envelope and filter.
- **A bigger voice count (16 or 32).** Deferred: eight is enough for the first version and keeps the summing simple. The count is a constant, so raising it later changes no saved data.
- **Exponential envelope curves.** Deferred: linear segments are simpler to test and are a fair first sound. A curve choice can change later without changing any saved parameter.
