# Open Compressor

A compressor plugin in the style of a stock DAW compressor (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                           # curve, detector, envelope, filter and compressor tests
cargo xtask bundle compressor --release    # target/bundled/<name>.vst3 and .clap
cargo run --release --bin compressor-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the envelope or detector on real material too (drums, a voice, a mix): the tests check levels and time constants, not how it sounds.

## Where things are

- `src/dynamics/`: the building blocks (ADR 0003), each with its own tests: `envelope.rs` (attack, release, auto release, ADR 0004), `filter.rs` (sidechain high-pass) and `delay.rs` (lookahead). The detector (peak/RMS, stereo link), the gain computer (the soft-knee curve) and the decibel conversions are from `crates/dynamics`. Keep them independent of each other and of the plugin: the family's limiter, gate and de-esser use the same blocks.
- `src/characters.rs`: what sets each character apart (ADR 0023), with its feedback curve in `src/dynamics/feedback.rs`, its attack and release in `src/dynamics/programme.rs`, and its harmonics in `src/saturation.rs`. `src/matching.rs` holds the loudness for the Compression knob. `src/character_tests.rs` measures them.
- `src/compressor.rs`: the blocks wired together, auto makeup (ADR 0005), sidechain routing (ADR 0006) and the lookahead's latency (ADR 0007).
- `src/lib.rs`: parameters, the sidechain bus, latency reporting and what the editor reads. `src/editor.rs`: the window, with every control in one view (the root's ADR 0022).
- `src/presets.rs`: the factory presets and what they keep (ADR 0013). A new parameter goes back to its default when a preset is applied; give it a value in the presets that need one, or add it to `KEPT` if presets should leave it alone.
- `crates/presets`: user presets as JSON files (ADR 0015). The editor's `PresetMenu` and the `user-preset` persist field are the only plugin-side parts.
- `src/host_tests.rs`: the plugin driven as a host drives it (ADRs 0017 and 0018). `crates/update-notice`, at the root: the opt-in update notice (ADR 0019, and ADR 0017 at the root). `src/accessibility.rs`: contrast arithmetic (ADR 0021); a new knob or switch needs the keyboard and screen-reader handling in `src/editor.rs`.
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Units (ADR 0011, ADR 0020), the Windows wizard (ADR 0010), the macOS package (ADR 0014) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0016) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate every buffer in `Compressor::new`, and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`, and `processing_never_allocates` makes the same check in the tests; keep it passing.
- **The latency is the lookahead** (ADR 0007), reported only from `activate()` (ADR 0017): `process` never changes it, and a new Lookahead asks the host to restart. Anything else that delays the audio must be added to `Compressor::latency`.
- **The curve the editor draws is the one applied:** both use `Settings::applied_curve`, and `static_curve_matches_the_formula` checks it against the published formula.
- **Clean keeps its sound:** with Saturation and Compression at zero it's bit for bit the compressor of v0.8.0, held by `clean_with_the_new_knobs_at_zero_is_bit_for_bit_the_old_compressor`.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `DetectionParam` and `CharacterParam` variant `#[id]`s, the `user-preset` persist key (ADR 0015), the user preset files' `plugin` ID, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's and AUv3's codes and identifiers (ADR 0011, ADR 0020), the installer's `AppId` (ADR 0010), the macOS package identifier (ADR 0014) and the Linux package name (ADR 0016). Renaming one breaks every saved session or install, so add new ones beside the old ones. Old sessions hold a persist key `advanced_view`, which is never used again (the root's ADR 0022).
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset. Auto-merge is on, so a pull request can be set to merge once those checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0009). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
