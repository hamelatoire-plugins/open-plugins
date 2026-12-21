# Open Polysynth

An eight-voice subtractive polysynth (VST3 and CLAP) in Rust, built with nice-plug: three oscillators (sine, saw, square), a resonant low-pass filter and an ADSR. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                  # voice, engine and parameter tests
cargo xtask bundle polysynth --release            # target/bundled/OpenPolysynth.vst3 and .clap
cargo run --release --bin polysynth-standalone
```

The tests cover the sound engine only. Listen to changes to the oscillators, the filter or the envelope in a host or the standalone: the tests check pitch, levels and stability, not how it sounds.

## Where things are

- `src/voice.rs`: one voice: the oscillators (PolyBLEP), the ADSR and the state-variable filter. `Voice::next_sample` is the hot path.
- `src/lib.rs`: the engine (voice allocation and stealing), the parameters, the MIDI handling and the plugin's identity. The editor is not built yet (`type Editor = ()`).
- `docs/adr/0001-design.md`: the first version's design, scope and what is left out.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`.
- **No latency.** The synth reports none. A change that adds latency needs an ADR first, since a host compensates for it.
- **Saved identities are permanent:** parameter `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID` (`HamelatoirePolyS`). Renaming one breaks every saved session. Add new ones at the end.
- **Stealing fades, never clicks:** a releasing voice is taken first, and a release always takes at least 5 ms (`MIN_RELEASE`).
- **GPL-3.0-or-later:** the project's licence. A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job means updating the ruleset.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label. Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
