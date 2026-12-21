# Open Frequency Shifter

A bass-voiced frequency shifter plugin (VST3 and CLAP) in Rust, built with nice-plug: the input is split at a crossover, the lows pass dry, and the highs move by a fixed number of Hz with an IIR all-pass Hilbert transformer. `README.md` covers the features and how to build it. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                          # the shifter and parameter tests
cargo xtask bundle frequency_shifter --release            # target/bundled/OpenFrequencyShifter.vst3 and .clap
cargo run --release --bin frequency-shifter-standalone -- --input-device ""
```

The tests check frequencies, levels and stability, not how it sounds. Listen to changes on a real bass.

## Where things are

- `src/shifter.rs`: the engine: the Linkwitz-Riley low and high bands, the highs' shift, the mix (ADR 0001).
- `src/hilbert.rs`: the all-pass Hilbert network, copied unchanged from Open Ring Modulator (its ADR 0003). A fix goes there too.
- `src/lib.rs`: the parameters, the plugin and its identities.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `processing_never_allocates` keeps this passing.
- **Mix 0 is bit-transparent and there's no latency:** the bands aren't summed at mix 0, and the filters need no lookahead (`mix_zero_is_bit_transparent`, ADR 0001). A change that adds latency must report it from `activate()`.
- **The lows below the crossover stay dry:** `the_lows_below_the_crossover_stay_dry`. The crossover's floor is 60 Hz, where the Hilbert network is still accurate.
- **The shift's sign:** positive shifts up (`the_highs_move_up_by_the_same_hz`).
- **No NaNs or denormals out:** non-finite input is treated as silence and the filter states are flushed.
- **Saved identities are permanent:** the parameter `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID`. Renaming one breaks every saved session.
- **GPL-3.0-or-later:** the project's licence. A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests. Stage files by exact path. Commit with the GitHub noreply address.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label. Leave the label to the user unless they name one.
