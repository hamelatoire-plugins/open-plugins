# Open Shimmer Reverb

A stereo shimmer reverb (VST3 and CLAP) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers. `src/shimmer.rs` is the engine, `src/grain.rs` the pitch shifter, `src/lib.rs` the parameters and the plugin, `src/editor.rs` the window, drawn with `crates/look`, and `crates/reverb-blocks` has what they share with Open Spring Reverb, and what the tests measure with.

## Commands

```sh
cargo test -p shimmer --lib
cargo xtask bundle shimmer --release
cargo run --release --bin shimmer-standalone -- --input-device ""
```

## Rules the code depends on

- **Mix 0 is bit-transparent, and no latency is reported** (ADR 0001).
- **The lows never enter the shimmer send:** its high-pass stays at or above 150 Hz, and the shifter only pitches up (`the_lows_never_climb`, ADR 0001).
- **The shimmer always decays:** the send is scaled by the network's power gain, and nothing is pitched high enough to fold back down (`the_shimmer_always_decays`, `a_held_note_at_full_shimmer_stays_bounded`, ADR 0002). Change the network's levels and `send_makeup` together.
- **Decay is the RT60** of the note as played (`the_tail_lasts_as_long_as_the_decay_says`).
- **The window draws from the engine's own functions** in `src/shimmer.rs`: `round_db`, `send_db` and `wet_db` (`the_drawn_rounds_are_what_is_heard`). Change them with the engine.
- **Every bass-voiced choice keeps the low end solid:** track down to 25 Hz, and listen on a real bass, since the tests check levels, decay and stability, not the sound.
- **Saved identities are permanent:** parameter `#[id]`s, the intervals' `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID`.
- **The README's picture:** `docs/screenshots/plugin.png` is the picture `shimmer-reverb` that `every_control_is_reached_from_the_keyboard_at_the_smallest_size` saves in the folder `LOOK_PICTURES` names.
