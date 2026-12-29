# Open Vibrato

A vibrato plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui: a delay line read at a delay swept by a tempo-synced LFO, with the depth in cents, a sine or triangle shape and stereo spread. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                              # delay line, filter and engine tests
cargo xtask bundle vibrato --release          # target/bundled/OpenVibrato.vst3 and .clap
cargo run --release --bin vibrato-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the delay or the modulation on real material too (guitar, keys, vocals, a sustained synth): the tests check pitch, rates and stability, not how it sounds.

## Where things are

- `src/delay.rs`: the delay line with Hermite interpolation (ADR 0003).
- `crates/lfo`, at the root and shared with the other modulation plugins: the shapes, the synced note lengths, and the phase locked to the song position (ADR 0005).
- `src/vibrato.rs`: the engine: the sweep from the depth in cents (ADR 0004), the shapes (ADR 0006), the delay, the crossfade to the bucket brigade (ADR 0016) and the output gain.
- `crates/pedal-blocks`, at the root: the bucket brigade, shared with Open Bass Pedalboard (ADR 0016).
- `src/presets.rs`: the factory presets and what they keep (ADR 0011). A preset sets every parameter but Output; add new ones at the end.
- `crates/presets`: user presets as JSON files in the Documents folder (ADR 0014).
- `src/lib.rs`: parameters, the host transport and what the editor reads. `src/editor.rs`: the window, with every control in one view (the root's ADR 0022).
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0010), the Windows wizard (ADR 0009), the macOS package (ADR 0012) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0015) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`, and `processing_never_allocates` makes the same check in the tests; keep it passing.
- **Old sessions sound the same:** Clean is the default and bit for bit the old sound (`clean_is_bit_for_bit_the_sound_from_before_the_bucket_brigade`, ADR 0016).
- **Depth 0 is an exact delayed copy with Clean, and there's no dry path:** the output is only the delayed signal and the plugin reports no latency (`depth_zero_is_a_pure_delayed_copy`, ADR 0004). Depth is in cents and the engine derives the sweep from the rate; don't turn it into milliseconds.
- **No NaNs or denormals out:** non-finite input is treated as silence, outputs are flushed, and the sweep is capped at 40 ms (`no_nans_or_denormals_at_extreme_settings`, `the_sweep_is_capped_so_a_slow_deep_vibrato_is_shallower`).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, the `user-preset` persist key (ADR 0014), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0010), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0012) and the Linux package name (ADR 0015). Renaming one breaks every saved session or install, so add new ones beside the old ones. Old sessions hold a persist key `advanced_view`, which is never used again (the root's ADR 0022).
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset. Auto-merge is on, so a pull request can be set to merge once those checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0008). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
