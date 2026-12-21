# Open Looper

A tempo-synced looper plugin (VST3 and CLAP) in Rust, built with nice-plug and egui. The skeleton is a stereo passthrough with an output gain; the loop engine is designed in `docs/adr/0001-looper-design.md`. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                # engine and parameter tests
cargo xtask bundle looper --release             # target/bundled/OpenLooper.vst3 and .clap
cargo run --release --bin looper-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. The loop buffer is allocated in `activate`, sized for the maximum loop length. `assert_process_allocs` fails debug builds that allocate in `process`; keep it passing.
- **Stopped is a bit-exact passthrough:** with the looper idle, the input reaches the output unchanged (ADR 0001).
- **No NaNs or denormals out:** non-finite input is treated as silence.
- **Latency is zero** unless the design says otherwise (ADR 0001); report any change through the host and never change it with a footswitch.
- **Saved identities are permanent:** the parameter `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID` and any installer or package identifiers. Renaming one breaks saved sessions; add new ones beside the old ones.
- **GPL-3.0-or-later:** the project's licence. A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests. Leave the `release:*` label to the user unless they name one.
- Commit with the GitHub noreply address. Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so.
