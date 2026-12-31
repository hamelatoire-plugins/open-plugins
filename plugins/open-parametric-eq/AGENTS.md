# Open Parametric EQ

An eight-band parametric EQ plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p parametric_eq --lib           # filter responses against the analytic formulas, glide, placement, analyzer
cargo xtask bundle parametric_eq --release  # target/bundled/<name>.vst3 and .clap
cargo run --release --bin parametric-eq-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the DSP and the display maths.

## Where things are

- `src/filter.rs`: the TPT state-variable section and the design of every band type (ADR 0003, 0004). `response_db` is the exact digital response; the editor draws it and the tests compare it with the textbook formulas and with measured audio.
- `src/eq.rs`: eight bands in series, stereo placement (ADR 0005) and the per-sample coefficient glide.
- `src/region.rs`: the part of the input a band works on, for its dynamics and for listening to it (ADR 0016).
- `src/makeup.rs`: auto gain, worked out from the curve (ADR 0017).
- `src/lib.rs`: parameters and the audio path. `src/editor.rs`: the graph, handles and band strip, with every control in one view (the root's ADR 0022).
- `src/presets.rs`: the factory presets (ADR 0011). Presets name parameters by ID, so the tests there catch a renamed or out-of-range one.
- `crates/presets`: user presets and the preset menu, shared by the family (ADR 0014).
- `src/spectrum.rs`, `src/display.rs`: taken from Open Spectrum Analyzer (ADR 0006).
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names. `a_dynamic_band_is_drawn_where_the_sound_has_taken_it` saves `plugin-eq.png`, the README's and the website's screenshot.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0010), the Windows wizard (ADR 0009), the macOS package (ADR 0013) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0015) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate every buffer in `activate()`, and only ever `try_lock` the shared spectrum there.
- **Smooth changes:** never write coefficients straight into a running band; go through `Equalizer::set_band`, which glides them (ADR 0003). The `a_sudden_change_glides_instead_of_clicking` test guards this.
- **Listening is never saved or rendered** (ADR 0016): it's in `Shared`, not a parameter. `closing_the_window_stops_listening_to_a_band` guards the first half.
- **New choices go last** in `BandType` and `BandSlope`, because presets count them. `BandSlope::BY_STEEPNESS` is the order the editor shows.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s (each band's get `_1` … `_8` appended), the `BandType`, `BandSlope`, `BandPlacement`, `AnalyzerMode` and `DisplayRange` variant `#[id]`s, the `user-preset` persist key (ADR 0014), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0010), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0013) and the Linux package name (ADR 0015). Old sessions hold a persist key `advanced_view`, which is never used again (the root's ADR 0022).
