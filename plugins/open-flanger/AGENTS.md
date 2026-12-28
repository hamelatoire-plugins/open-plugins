# Open Flanger

A stereo flanger plugin (VST3 and CLAP, plus Audio Units, v2 and v3, on macOS) in Rust, built with nice-plug and egui: a short delay (0.1 to 10 ms) swept by a tempo-synced LFO against the dry signal, or against a fixed reference tap in Through-zero mode, with feedback, invert, stereo phase and a dry/wet mix. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                              # delay line, filter and engine tests
cargo xtask bundle flanger --release          # target/bundled/OpenFlanger.vst3 and .clap
cargo run --release --bin flanger-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the delay, the modulation, the feedback or the modes on real material too (drums, cymbals, guitar, pads): the tests check delays, the comb's response and stability, not how it sounds.

## Where things are

- `src/delay.rs`: the delay line with Hermite interpolation (ADR 0003) and the one-pole high-cut.
- `crates/lfo`, at the root and shared with the other modulation plugins: the shapes, the synced note lengths, and the phase locked to the song position (ADR 0005).
- `src/flanger.rs`: the engine: the sweep and feedback (ADR 0004), through-zero with its reference tap (ADR 0006), the mode and polarity crossfades, the mix and output gain, and `magnitude`, the response the editor draws.
- `src/presets.rs`: the factory presets and what they keep (ADR 0011).
- `crates/update-notice`, at the root: the opt-in update notice (ADR 0015, and ADR 0017 at the root).
- `src/accessibility.rs`: contrast checks (ADR 0018). `src/host_tests.rs`: block-size and sample-rate checks (ADR 0016).
- `crates/presets`: user presets as JSON files (ADR 0013). Its file access is GUI-thread only; don't call it from `process`.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Units (ADR 0010, ADR 0019), the Windows wizard (ADR 0009), the macOS package (ADR 0012) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0014) from (root ADR 0015).
- `src/lib.rs`: parameters, the host transport and what the editor reads. `src/editor.rs`: the window, with every control in one view (the root's ADR 0022).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.

## Rules the code depends on

- **Latency is reported only from `activate()`** and never changes from a parameter (ADR 0016).
- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`, and `processing_never_allocates` makes the same check in the tests; keep it passing.
- **Mix 0 is bit-transparent and there's no latency:** the dry path is never delayed or filtered, including in Through-zero mode (`mix_zero_is_bit_transparent`, ADRs 0004 and 0006).
- **The taps are read before the sample is written:** so the feedback loop is exactly the delay long and `magnitude` matches the engine (`the_comb_notches_where_the_response_says`). Change both together.
- **No NaNs or denormals out:** non-finite input is treated as silence, states are flushed, feedback is capped at ±90% and soft-clipped (`no_nans_or_denormals_at_extreme_settings`, `stable_at_max_feedback`).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's and AUv3's codes and identifiers (ADR 0010, ADR 0019), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0012) and the Linux package name (ADR 0014). Renaming one breaks every saved session or install, so add new ones beside the old ones. Old sessions hold a persist key `advanced_view`, which is never used again (the root's ADR 0022).
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset. Auto-merge is on, so a pull request can be set to merge once those checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0008). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
