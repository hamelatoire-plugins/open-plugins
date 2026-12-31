# Open Utility

A utility plugin (gain, pan with a pan law, split pan, width, phase, mono and bass mono, swap, channel modes, DC filter, mute) in VST3 and CLAP, plus an Audio Unit on macOS, in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p open_utility --lib           # gain, pan law, phase, swap, mono, width, filters, glides
cargo xtask bundle open_utility --release  # target/bundled/OpenUtility.vst3 and .clap
cargo run --release --bin utility-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing and the meter.

## Where things are

- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.

`packaging.toml` holds what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0012), the Windows wizard (ADR 0011), the macOS package (ADR 0014) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0016) from (root ADR 0015).

## Rules the code depends on

- **Nothing clicks:** every stage is coefficients that glide to their targets (ADR 0004), switches included. A new parameter goes through a `Glide` in `Utility`, never straight into the audio. `every_switch_glides_instead_of_jumping` checks it; add new settings to it.
- **The defaults are transparent:** with every parameter at its default the output equals the input (`defaults_pass_the_signal_through_unchanged`), which is why the pan law defaults to 0 dB (ADR 0005).
- **The stage order is fixed:** DC filter, channel matrix, width, output matrix (ADR 0003). Changing it changes how saved sessions sound.
- **Real-time safe `process`:** the chain and the meter run on the audio thread (ADR 0008). Nothing allocates after `activate`, and nothing locks.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `PanLaw` and `ChannelMode` variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0012), the installer's `AppId` (ADR 0011), the macOS package identifier (ADR 0014) and the Linux package name (ADR 0016). The gain parameter's range, -37 to +36 dB with `-inf` below -36 (ADR 0007), is saved too.
- **User presets are files:** each one is `<name>.json` in the per-user Documents folder, read and written on the GUI thread only (ADR 0015). The code is `crates/presets`. Its `plugin` field is the CLAP ID, so renaming `CLAP_ID` or `Plugin::NAME` orphans or moves every user preset. The `user-preset` persisted field is saved in sessions the same way.
