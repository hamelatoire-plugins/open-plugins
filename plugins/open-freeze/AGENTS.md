# Open Freeze

A bass freeze plugin in Rust (nice-plug). See README.md. Ported from the Open Bass Pedalboard freeze (ADR 0045 in that repository).

## Commands

```sh
cargo test -p freeze --lib
cargo xtask bundle freeze --release
cargo run --release --bin freeze-standalone -- --input-device ""
```

## Where things are

- `src/freeze.rs`: the engine. `src/lib.rs`: the parameters and the plugin.
- `src/view.rs`: what the audio thread tells the window, through atomics only.
- `src/editor.rs`: the window, drawn with `crates/look`.

## Rules the code depends on

- **Zero latency:** the freeze holds sound it has already heard.
- **Off is a bit-exact bypass** (`off_is_a_bit_exact_bypass`).
- **Period lock:** the loop is a whole number of periods; keep the seam weights summing to one.
- **Saved identities are permanent:** parameter ids, the CLAP id and the VST3 class id.
- **The README's picture:** `docs/screenshots/plugin.png` is the picture `freeze` that `every_control_is_reached_from_the_keyboard_at_the_smallest_size` saves in the folder `LOOK_PICTURES` names.
