# Drum synth: design note

Status: first draft, for the skeleton PR. Nothing here beyond the kick is built yet.

## What it is

A drum synth instrument (VST3 and CLAP, plus an Audio Unit on macOS through clap-wrapper, as in
the other plugins). It makes its drum sounds from oscillators and envelopes rather than from
samples, and it's played from MIDI: each drum sits on its own note, in the GM drum map as far as
it goes (kick on C1, note 36, as the pad sampler prints it).

## Voices

Each drum is one voice with a few controls, all built from the same blocks:

- **Kick:** a sine whose pitch falls from a punch to a sub tail under an exponential decay. Built
  in the skeleton ([`src/kick.rs`](../src/kick.rs)).
- **Snare:** a tone pair (body sine plus a pitch-dropped second sine) mixed with filtered noise,
  each with its own decay.
- **Clap:** several short noise bursts a few milliseconds apart, then a longer tail.
- **Hi-hat (closed and open):** a bank of square or detuned oscillators, high-passed, with a
  short decay for closed and a long one for open; a choke so a closed hat cuts an open one.
- **Tom:** like the kick, with its own start and end pitch and a longer decay.

Each voice has tune, decay, level and pan, and a velocity amount, the same way the pad sampler
gives each pad a tune, level, pan and velocity (see the pad sampler's ADRs). Bass voicing does not
apply: these are drums, but the kick keeps its tail down to about 40 Hz, the way the bass pedalboard
keeps its low end.

## Playing

- One voice per drum note, retriggered by each note-on (a drum is a one-shot, so a note-off does
  nothing and the decay plays out).
- The hats choke each other. Other voices play over each other.
- Polyphony follows the drums: one voice per drum, so there's no voice stealing in the first
  version.
- Latency: none. No oversampling and no lookahead, so nothing needs reporting to the host.

## Real-time rules

The same as the other plugins (see `AGENTS.md`): nothing is allocated in `process`, nothing
locks on the audio thread, and every output is finite and flushed. Voices are fixed-size structs
in the plugin, so `assert_process_allocs` keeps passing.

## What's not decided

- **A window.** The skeleton has none (`editor` returns `None`), so the plugin is driven from its
  parameters in the host. The first editor will show one stompbox-style strip per drum, with a
  tune, decay and level knob each. Open question: a grid like the pad sampler's, or a row.
- **Pattern or sequencing.** Out of scope: the host sends the notes.
- **Sample layers or import.** Out of scope: that's the pad sampler.
- **Presets.** Later, once the voices have their controls. Same pattern as the other plugins'
  factory and user presets.

## Plan

1. **Skeleton (this PR):** the plugin builds, the kick plays from note 36, unit tests cover the
   kick.
2. **Snare, clap, hats and tom:** one voice per PR, each with its tests (pitch, level, decay,
   stability), and listened to on a real kit.
3. **Parameters and editor:** per-drum knobs, the window at 900 x 600, screenshots for the PR.
4. **Presets and the release:** factory presets, the CI workflow and installers copied from the
   family, a release label.

Each step adds controls at the end of the parameter list, never renumbering a saved one, as the
other plugins' ADRs require.
