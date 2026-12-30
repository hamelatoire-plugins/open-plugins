# Open Correlation Meter

A stereo correlation and true-peak meter plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Where things are

- `src/correlation.rs` and `src/true_peak.rs`: the two measurements, tested against known signals.
- `src/meter.rs`: both together, and the atomics that take the readings to the window.
- `src/editor.rs`: the window, from the root's `crates/look`. `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws it, and saves pictures in the folder `LOOK_PICTURES` names.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit, the Windows and macOS installers and the Linux packages from (the root's ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate in `activate`, never in `process`, never lock on the audio thread.
- **Audio passes through untouched:** the meter only listens. The one exception is a non-finite sample, which becomes silence (`conforms_to_the_family_rules`).
- **Saved identities are permanent from the first release:** `CLAP_ID` and `VST3_CLASS_ID` in users' projects, the identities in `packaging.toml`, and any parameter `#[id]`s added later.
- **Correlation never returns NaN:** silence reads 0, also after a signal (`a_signal_that_stops_reads_zero_after_the_window`).
- **Standard true peaks:** don't loosen the tolerances of `the_ebu_test_tones_read_within_their_tolerance`. A fix to `src/true_peak.rs` goes in Open Loudness Meter and Open Limiter too.
- **Only the user resets the highest peaks** (ADR 0001).

## Known validator failure

clap-validator at `152b982`, the revision CI pins, crashes in `param-conversions` with "attempt to divide by zero. This is a bug in the validator". The fault is the validator's: `src/tests/plugin_instance/params.rs` divides 4000 by the number of parameters, and this plugin has none. CLAP allows that. With that division guarded, every test the validator runs on this plugin passes. Don't add a parameter to get round it: a parameter's `#[id]` is permanent. The validator's commit `1a75a3c7` (16 September 2026) fixes it, but no release has it yet (checked 29 December 2026). Once CI pins one that does, delete the exception for this plugin in `.github/workflows/build.yml` and this section.
