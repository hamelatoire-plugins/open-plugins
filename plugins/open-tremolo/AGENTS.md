# Open Tremolo

A stereo tremolo and auto-pan plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui: an LFO with six shapes, free or tempo-synced, moving the level or the pan position, with stereo phase and a harmonic (band-split) mode. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p tremolo --lib           # LFO, gain laws, crossover and engine tests
cargo xtask bundle tremolo --release  # target/bundled/OpenTremolo.vst3 and .clap
cargo run --release --bin tremolo-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the shapes, the gain laws or the harmonic mode on real material too (guitar, keys, drums, pads): the tests check levels, timing and stability, not how it sounds.

## Where things are

- `src/lfo.rs`: the shapes and Smooth, the random values hashed from the cycle number, the synced note lengths, and the position locked to the song (ADR 0004).
- `src/tremolo.rs`: the engine: the tremolo and pan laws (ADR 0003), the Linkwitz-Riley crossover for the harmonic mode (ADR 0005), and the gain slew and harmonic crossfade (ADR 0006).
- `src/presets.rs`: the factory presets, applied by the editor through the host (ADR 0011). Choices are stored by index, so don't reorder enum variants.
- `crates/presets`: user presets, shared by the family (ADR 0014).
- `src/lib.rs`: parameters, the host transport and what the editor reads. `src/editor.rs`: the window, with its simple and advanced views (ADR 0013). A new control goes in one view or the other; an advanced-only one that changes the sound also goes in `TremoloParams::hidden_changes`.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0010), the Windows wizard (ADR 0009), the macOS package (ADR 0012) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0015) from (root ADR 0015).

## Rules the code depends on

- **Depth 0 is bit-transparent and there's no latency:** with the harmonic mode off, every gain lands exactly on 1 (`depth_zero_is_bit_transparent`, ADR 0003), and nothing looks ahead (`no_latency`, ADR 0006).
- **Click-free:** every gain goes through the 1.5 ms slew and the harmonic mode crossfades (`hard_edges_and_mode_changes_do_not_click`, `switching_harmonic_mode_crossfades`). Don't bypass them for a new shape or mode.
- **No gain above unity:** the tremolo and the pan only turn the sound down; only Output boosts.
- **No NaNs or denormals out:** non-finite input is treated as silence and the filter states are flushed (`no_nans_or_denormals`).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, the `advanced_view` and `user-preset` persist keys (ADR 0013, ADR 0014), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0010), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0012) and the Linux package name (ADR 0015).
