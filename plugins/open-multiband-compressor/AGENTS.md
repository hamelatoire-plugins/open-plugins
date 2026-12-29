# Open Multiband Compressor

A three-band compressor plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                     # crossover sum, per-band compression, solo/mute/bypass, mix, presets, blocks
cargo xtask bundle multiband_compressor --release    # target/bundled/<name>.vst3 and .clap
cargo run --release --bin multiband-compressor-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing and the display maths. Listen to changes to the crossover or the envelopes on real material too (drums, a voice, a mix): the tests check levels and phase, not how it sounds.

## Where things are

- `crates/crossover`, shared with Open Band Splitter: the Linkwitz-Riley crossovers, the allpass compensation and the dry path's matching allpasses (ADR 0003, 0004), the crossover spacing, and `band_response_db`, which the editor draws.
- `src/multiband.rs`: the bands' compressors, solo/mute/bypass (ADR 0005), mix, link and the global gains.
- `src/dynamics/`: Open Compressor's blocks (ADR 0006). The detector and gain computer are from `crates/dynamics`; `envelope.rs` is this plugin's own version, so keep it in step with Open Compressor's, apart from what ADR 0016 adds. Each band's Auto release is off by default, for saved sessions (ADR 0016).
- `src/lib.rs`: parameters, the audio path and what the editor reads. `src/editor.rs`: the spectrum with the crossover handles, the band strips and the meters, with every control in one view (the root's ADR 0022).
- `src/presets.rs`: the factory presets and the parameters they keep (ADR 0011). A new parameter goes back to its default whenever a preset is applied: give it a value in the presets that need one, or add it to `KEPT`.
- `crates/presets`: user presets as JSON files (ADR 0014, from Open Lo-fi's ADR 0016). The `user-preset` field in `src/lib.rs` is the menu's saved selection.
- `src/spectrum.rs`, `src/display.rs`: taken from Open Parametric EQ (and before that Open Spectrum Analyzer).
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0010), the Windows wizard (ADR 0009), the macOS package (ADR 0012) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0015) from (root ADR 0015).

## Rules the code depends on

- **The bands sum flat:** every band must go through the allpasses of the splits it doesn't pass through, and the dry path through all of them. `bands_sum_to_the_allpassed_input` and `neutral_settings_are_flat_at_every_sample_rate` guard this; keep them passing.
- **Real-time safe `process`:** allocate every buffer in `activate()` or `MultibandCompressor::new`, and only ever `try_lock` the shared spectrum on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`, and `processing_never_allocates` makes the same check in the tests.
- **No latency:** the crossovers are IIR, so the plugin reports none. Anything that delays the audio must be reported with `set_latency_samples` and the dry path delayed to match.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s (each band's get `_1` … `_3` appended), the `DetectionParam` variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0010), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0012) and the Linux package name (ADR 0015). Renaming one breaks every saved session or install, so add new ones beside the old ones. Old sessions hold a persist key `advanced_view`, which is never used again (the root's ADR 0022).
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset. Auto-merge is on, so a pull request can be set to merge once those checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0008). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
