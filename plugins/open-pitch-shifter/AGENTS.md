# Open Pitch Shifter

A pitch shifter for any sound, granular or following one note (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                              # shifter tests on synthetic tones and noise
cargo xtask bundle pitch_shifter --release    # target/bundled/<name>.vst3 and .clap
cargo run --release --bin pitch-shifter-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the shifter on real material too (a voice, a chord, drums): the tests check pitch and level, not how natural it sounds.

## Where things are

- `src/shifter.rs`: the granular shifter (ADR 0003), Correlate and Jitter (ADR 0004) and the latency (ADR 0005).
- `src/engine.rs`: chooses between the grains and the shifter that follows the note, `crates/psola` at the root, shared with Open Formant Shifter (ADR 0015).
- `src/lib.rs`: parameters, MIDI control (ADR 0006), latency reporting and what the editor reads. `src/editor.rs`: the window. `src/presets.rs`: the factory presets (ADR 0011). `crates/presets`: user presets as JSON files (ADR 0013).
- `crates/notes`, at the root: note names. `src/pitch.rs`: the McLeod pitch detector from Open Auto Pitch, built only for the tests.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0010), the Windows wizard (ADR 0009), the macOS package (ADR 0012) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0014) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate every buffer in `Engine::new`, and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`, and `processing_never_allocates` makes the same check in the tests; keep it passing.
- **The latency of the grains is half a grain, the search radius and the interpolation margin** (ADR 0005), and of Follow note 80 ms (ADR 0015). A grain may never read a sample that hasn't arrived; changing where grains start, the search radius or the interpolation means checking that bound. The plugin tells the host whenever Grain size or Follow note changes it, through `latency_changed` in `process`: CLAP allows `set_latency_samples` only in `activate` (`a_latency_change_while_processing_restarts_a_clap_host`).
- **Follow note is off by default**, and off, the output is the grains' own, bit for bit (`with_follow_off_the_grains_are_untouched`), so old sessions sound as they did.
- **No shift passes the input through:** `no_shift_passes_the_input_through_after_the_latency` checks it in `src/shifter.rs` with Correlate on and off, and in `src/engine.rs` with Follow note on; a change to the window, the scheduling or the search must keep it passing.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0010), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0012) and the Linux package name (ADR 0014). Renaming one breaks every saved session or install, so add new ones beside the old ones.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset. Auto-merge is on, so a pull request can be set to merge once those checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0008). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- User presets are the JSON files of ADR 0013 and the `user-preset` persisted field: keep the `#[persist]` key and the folder name `Hamelatoire/Open Pitch Shifter/Presets` stable, since renaming either hides existing presets.
- After a release, `/update-website` brings `site/` up to date with it.
