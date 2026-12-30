# Open Metronome

A metronome that follows the host's tempo, time signature and song position (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. Unreleased. Read the ADR in `docs/adr/` before changing what it covers.

## Commands

```sh
cargo test -p metronome --lib           # the clock, the sounds, the whole plugin and its window
cargo xtask bundle -p metronome --release   # target/bundled/OpenMetronome.vst3 and .clap
```

## Where things are

- `src/clock.rs`: which sample each click falls on (ADR 0002). Its tests play a host's transport through it, in `src/clock/tests.rs`.
- `src/click.rs`: the four sounds (ADR 0003).
- `src/lib.rs`: the parameters, and the mix with the input. Its tests, in `src/tests.rs`, measure the plugin's output.
- `src/editor.rs`: the window. With `LOOK_PICTURES` set to a folder, `every_control_is_reached_from_the_keyboard_at_the_smallest_size` saves pictures of it there. `docs/screenshots/plugin.png` is one.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit, the Windows and macOS installers and the Linux packages from (the root's ADR 0015).

## Rules the code depends on

- **A click is on the sample nearest its beat, at any block size** (`every_click_is_on_the_nearest_sample_at_any_block_size`, and `the_sound_of_every_click_starts_on_the_beats_exact_sample` for the sound itself). Loops, jumps, tempo changes and odd time signatures each have a test: a change to the clock needs one too.
- **Between clicks the input passes bit for bit** (`between_clicks_the_input_passes_bit_for_bit`).
- **Saved identities:** the table in ADR 0004, held by `the_saved_ids_stay_as_they_are`.
