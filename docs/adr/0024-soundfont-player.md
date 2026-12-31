---
status: proposed
---

# SoundFont player

This is the first design pass for the sampled-instrument bank player in the [roadmap](../roadmap.md). It accepts MIDI and loads a user's `.sf2`; it does not ship a bank. A SoundFont is a hierarchy of presets, instruments, zones, generators and modulators, with zones selecting samples by key and velocity. A reader that only plays a sample per key would not play the format as intended ([SoundFont 2.01 specification](https://www.synthfont.com/sfspec24.pdf)).

## File and saved state

**Save the chosen file's path, not a copy of its contents.** SoundFonts can be hundreds of megabytes, so embedding one in a host project would make project state unexpectedly large. When the path is unavailable, keep the plugin silent, show that the bank needs to be found again, and let the user select it. Never fetch a bank or include one in the repository; each bank's licence belongs to its author.

The editor lists the bank's presets with their bank and program numbers. A preset selection is saved as stable plugin state. Notes, velocity, pitch bend, modulation wheel and sustain pedal pass to the selected preset. The first version follows key and velocity zones, sample loops, tuning, filters and envelopes in the bank. The six global envelope, brightness and level controls in the roadmap modify the selected instrument without rewriting its data.

The bank's reverb and chorus sends go to separate stereo auxiliary outputs. The plugin has no built-in reverb or chorus. This is a requirement for the engine choice: an engine that only returns its internally effected stereo mix cannot meet it.

## Engine decision still to make

The loader and synthesizer must be prepared away from the audio thread. The audio thread receives a complete engine through the mailbox pattern in [design patterns](../design-patterns.md#build-hand-over-retire); it must not read files, allocate, lock, wait or free a large bank. MIDI events are handled at their sample offsets, and rendering must remain independent of host block size.

| Candidate | Evidence | Question to settle |
|---|---|---|
| [RustySynth](https://github.com/sinshu/rustysynth) | Pure Rust, MIT, SoundFont MIDI synthesis, and a public MIDI-message method ([API](https://docs.rs/rustysynth/latest/rustysynth/struct.Synthesizer.html)) | Can its synthesis be used without its internal effects, with independent SoundFont send levels on auxiliary outputs, and without allocation in the host's process path? |
| [OxiSynth](https://github.com/PolyMeilex/OxiSynth) | Pure Rust SoundFont synthesizer; LGPL-2.1 is compatible with this repository's GPL-3.0-or-later licence ([crate metadata](https://docs.rs/crate/oxisynth/latest/source/Cargo.toml)) | Does it expose the separate sends and real-time behavior the plugin needs, and is its current API suitable to pin? |
| [FluidLite](https://github.com/katyo/fluidlite-rs) | Rust bindings to FluidLite, whose stated purpose is a small synth without external dependencies; the bindings are LGPL-2.1 ([API](https://docs.rs/fluidlite/latest/fluidlite/)) | Can its C build and event/render calls meet our cross-platform build and real-time requirements, and can its sends be routed separately? |
| Implement the needed SF2 synthesis in this repository | `crates/sample-voice` already provides sample playback, filters and envelopes | This adds a large format and modulation implementation to own. It is only justified if the existing engines cannot expose the required outputs or real-time behavior. |

The initial plugin uses [RustySynth](https://github.com/sinshu/rustysynth), a pure-Rust MIT-licensed SF2 synthesizer. It renders the selected preset's key and velocity zones, samples, loops, tuning, filters and envelopes, handles MIDI note, bank, program, pitch bend, modulation and sustain messages, and renders to stereo. Its effects are internal: `Synthesizer` keeps them private and adds their returns back into its main stereo blocks ([source, `render_block`](https://docs.rs/rustysynth/latest/src/rustysynth/synthesizer.rs.html)). OxiSynth has the same public-output limit: its write methods expose the synth output, and its API provides built-in effect controls rather than separate send buffers ([API](https://docs.rs/oxisynth/latest/oxisynth/struct.Synth.html)).

Until the sends have outputs of their own, the Reverb and Chorus knobs set how much goes to RustySynth's internal effects ([plugin ADR 0002](../../plugins/open-soundfont-player/docs/adr/0002-reverb-and-chorus-are-midi-sends.md)).

The first plugin slice starts with the supported stereo path and does not claim the roadmap's separate effect buses or global envelope controls. Those stay open until an engine can expose zone sends and global articulation controls without breaking the audio-thread rules. A restored bank is loaded synchronously during activation so playback can start on the first block, while a bank chosen in the editor is loaded on the host's background task thread. Both paths build the engine away from the audio thread and hand it over through the mailbox pattern. Its voice pool and render buffers are configured when the engine is created. Rendering and MIDI events run on the audio thread; the chosen bank is never parsed there.

## Considered options

- **Embed the bank in saved state:** rejected. A project can grow by hundreds of megabytes, and hosts may copy that state during save and undo.
- **Save a path and load on the audio thread:** rejected. File I/O and bank construction can block, and a large bank cannot be retired safely on the real-time thread.
- **Use an existing SF2 engine for the first stereo implementation:** chosen. The requested multi-output and global control features remain open, since the public engines checked here expose an internally effected stereo output.
- **Start by writing an SF2 parser and synth:** held until the spike shows whether an existing GPL-compatible engine can meet the requirements. The standard includes layered zones and modulation, so this is a substantial ongoing implementation.

## Consequences

- No sample bank is committed or bundled. A project opened on another computer may need its owner to locate the bank again.
- RustySynth is the dependency for the initial implementation. Separate effect outputs, global envelope controls and the supported SF2 feature limits still need to be settled before this ADR can be accepted as built.
- The engine handover, MIDI timing, memory lifetime and auxiliary output behavior must be verified before the first release.
