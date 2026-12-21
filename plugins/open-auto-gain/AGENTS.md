# Open Auto Gain

A standalone auto gain plugin (VST3 and CLAP) in Rust, built with nice-plug. It is the bass pedalboard's auto gain (its ADR 0022, with the measure and speed from its ADR 0050), ported as a plugin. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                              # the law and the processing tests
cargo xtask bundle auto_gain --release        # target/bundled/AutoGain.vst3 and .clap
cargo run --release --bin auto-gain-standalone -- --input-device ""
```

## Where things are

- `src/auto_gain.rs`: the level law, copied unchanged from Open Bass Pedalboard (`src/auto_gain.rs`, its ADR 0022 and ADR 0050). A fix goes there too.
- `src/dsp.rs`: the helpers the law needs, copied unchanged from the same project.
- `src/lib.rs`: the parameters, the sidechain reference and the plugin's `process`.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`.
- **No NaNs or denormals out:** non-finite input is treated as silence, and the law flushes its states.
- **Off is a bit-exact unity gain:** `off_is_a_bit_exact_unity_gain` keeps that true.
- **No latency:** the law is causal, and the plugin reports none.
- **Saved identities are permanent:** the `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID` and the AU codes once released. Renaming one breaks saved sessions.
- **GPL-3.0-or-later:** the project's licence. A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests. Auto-merge is on, so a pull request can be set to merge once its checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label. Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
