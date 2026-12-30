# Open De-Esser

A de-esser plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p de_esser --lib           # DSP, spectrum, display and preset tests on synthetic signals
cargo xtask bundle de_esser --release  # target/bundled/OpenDeEsser.vst3 and .clap
cargo run --release --bin de-esser-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the DSP, the analysis and the curve maths.

## Where things are

- `src/deesser.rs`: the DSP, with no plugin types: band filters, envelope, gain computer, split-band and wideband output. Most behaviour is tested here.
- `src/lib.rs`: parameters, the plugin, and the hand-over to the editor.
- `src/editor.rs`: the controls in three sections, the spectrum with the band and the live cut, the reduction history and the meters.
- `src/presets.rs`: the factory presets and what they keep (ADR 0011), tested in `src/tests.rs`. A new parameter goes back to its default when a preset is applied; give it a value in the presets that need one, or add it to `KEPT` if presets should leave it alone.
- `crates/presets`: user presets, shared by the family (ADR 0014).
- `crates/update-notice`, at the root: the opt-in update notice (ADR 0016, and ADR 0017 at the root). `src/accessibility.rs`: contrast maths (ADR 0019). `src/host_tests.rs`: block-size and sample-rate checks (ADR 0017).
- `src/spectrum.rs` and `src/display.rs`: taken from Open Spectrum Analyzer.
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Units (ADR 0010, ADR 0018), the Windows wizard (ADR 0009), the macOS package (ADR 0012) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0015) from (root ADR 0015).

## Rules the code depends on

- **Transparent at no reduction:** split-band mode is `x - (1 - g) * band(x)`, so with no reduction the output is the input sample for sample (ADR 0003). Keep that form when changing the filters; the tests check it, and that split-band never boosts.
- **Real-time safe `process`:** the DSP and, while the window is open, two FFTs run on the audio thread (ADR 0006). Allocate every buffer in `activate()`, and only ever `try_lock` the shared spectrum there.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `#[persist]` keys (`user-preset`), the `Filter` and `Mode` variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's and AUv3's codes and identifiers (ADR 0010, ADR 0018), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0012) and the Linux package name (ADR 0015). Old sessions hold a persist key `advanced_view`, which is never used again (the root's ADR 0022).
