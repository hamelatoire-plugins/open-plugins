# Open Channel Strip

A console-style channel strip plugin (VST3 and CLAP, plus an Audio Unit and AUv3 on macOS) in Rust, built with nice-plug and egui, with a choice of analog colours (sound characters). `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                              # filter, gate, compressor, colour, stereo and strip tests
cargo xtask bundle channel_strip --release    # target/bundled/ChannelStrip.vst3 and .clap
cargo run --release --bin channel-strip-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the DSP on real material too (a voice, drums, a mix): the tests check levels, curves and time constants, not how it sounds.

## Where things are

- `src/strip.rs`: the sections wired together in console order, the EQ/compressor swap and the faded section switches (ADR 0003). `Settings` is everything the strip is set to.
- `src/colour.rs`: the colours (sound characters) and their profiles (ADR 0009), and the antialiased colour stage (ADR 0007).
- The sections, each with its own tests: `src/filter.rs` (state-variable filters, ADR 0004), `src/gate.rs` (ADR 0005), `src/dynamics/` (the family's compressor blocks, ADR 0006: the detector and gain computer are from `crates/dynamics`, and `envelope.rs` stays the same as Open Compressor's), and `src/stereo.rs` (ADR 0008).
- `src/level_match.rs`: the loudness in and out, for the MATCH LEVEL button (ADR 0024). It never changes the audio.
- `src/presets.rs`: the factory presets, applied by the editor through the host (ADR 0016). A new preset is an entry in `PRESETS`.
- `crates/presets`: save, load and delete user presets as JSON files (ADR 0017).
- `crates/update-notice`, at the root: the opt-in update notice (ADR 0019, and ADR 0017 at the root). `src/host_tests.rs`: block-size and sample-rate checks (ADR 0020).
- `src/lib.rs`: parameters and what the editor reads. `src/editor.rs`: the window, with every control in one view (the root's ADR 0022).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Units (ADR 0013, ADR 0021), the Windows wizard (ADR 0012), the macOS package (ADR 0015) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0018) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate everything in `Strip::new`, and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`, and `processing_never_allocates` makes the same check in the tests; keep it passing.
- **No latency:** nothing in the strip delays the audio (the colour stage is antialiased with ADAA rather than oversampled, ADR 0007). Anything that would (lookahead, oversampling) must be reported to the host with `set_latency_samples`.
- **Clean at 0 % is transparent:** `clean_colour_at_zero_amount_is_bit_for_bit_transparent` and `with_every_section_off_it_passes_audio_bit_for_bit` check it. The character profiles are part of how saved sessions sound: add a new character rather than retune a shipped one.
- **The curve the editor draws is the one applied:** both use `filter::Coefs` and `Settings::band` (which applies the colour's Q), and `the_drawn_response_is_the_measured_one` checks it.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s (including the EQ bands' `lf`/`lmf`/`hmf`/`hf` prefixes), the `OrderParam` and `Character` variant `#[id]`s, the `user-preset` persist key (ADR 0017), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's and AUv3's codes and identifiers (ADR 0013, ADR 0021), the installer's `AppId` (ADR 0012), the macOS package identifier (ADR 0015) and the Linux package name (ADR 0018). Renaming one breaks every saved session or install, so add new ones beside the old ones. Old sessions hold a persist key `advanced_view`, which is never used again (the root's ADR 0022).
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset. Auto-merge is on, so a pull request can be set to merge once those checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0011). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
