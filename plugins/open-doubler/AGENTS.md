# Open Doubler

A doubler for voices and guitars (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. It's unreleased. `README.md` covers the features and how to build it. Read the ADR in `docs/adr/` before changing what it covers.

## Commands

```sh
cargo test -p doubler --lib
cargo xtask bundle -p doubler --release      # target/bundled/OpenDoubler.vst3 and .clap
cargo run -p doubler --release --bin doubler-standalone -- --input-device ""
```

## Where things are

- `src/engine.rs`: the whole sound: the dry path, the cuts, the levels and places of the four voices, and the song's position.
- `src/voice.rs`: one copy: the speed that detunes it, and the jumps that keep it near its delay (ADR 0001).
- `src/drift.rs`: the random drift, from the song's position (ADR 0002).
- `src/line.rs`: the delay line, and reading it between samples.
- `src/lib.rs`: the parameters, `process`, and what the window reads. `src/presets.rs`: the factory presets. `crates/presets`: user presets as JSON files.
- `src/editor.rs`: the window. `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws it, and saves pictures of it in the folder `LOOK_PICTURES` names.
- `src/tests.rs`: the engine measured on made-up signals, and the presets and identities.
- `crates/look` and `crates/update-notice`, at the root: the window's look, and the opt-in update notice.
- `packaging.toml`: what the scripts in the root `packaging/` build the Audio Unit, the installers and the Linux packages from.

## Rules the code depends on

- **The dry sound is only multiplied by its level:** no latency, and bit for bit at 0 dB (`the_take_passes_bit_for_bit_with_the_voices_off`).
- **Only the detune and the pitch drift change a voice's speed.** Everything that moves its delay goes through a jump (`Voice::start_jump`), so nothing else bends its pitch (ADR 0002).
- **A voice reads at least 8 samples behind the input.** `MIN_DELAY_MS` leaves room for the slip and a fade, so raise it with `HARD_MS` or `FADE_MS`.
- **The song's position decides what's random and when things are worked out,** so a bounce matches and the block size changes nothing (`the_song_sounds_the_same_each_time_it_plays_from_the_same_place`).
- **Nothing clicks:** `nothing_clicks_when_a_voice_or_a_setting_changes`.
- **Mono is checked:** `folded_to_mono_the_starting_sound_stays_even` (ADR 0004).
- **Saved identities are permanent from the first release:** ADR 0003 lists them.

The tests measure pitch, level and timing, not the sound: listen to a change to the engine on a real voice and a real guitar.
