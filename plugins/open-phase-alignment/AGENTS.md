# Open Phase Alignment

A phase and polarity alignment plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui: it lines up two signals in time and polarity, for two mics on one source or a DI and an amp. `README.md` covers the features and how to build it. `docs/design.md` records the decisions and what's still open. `docs/adr/` will hold the ADRs once the design is settled; read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                   # alignment maths and plugin tests
cargo xtask bundle phase_alignment --release       # target/bundled/PhaseAlignment.vst3 and .clap
cargo run --release --bin phase-alignment-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes on real bass (a DI and an amp, or two mics on a cabinet): the tests check lag, polarity and stability, not how it sounds.

## Where things are

- `src/alignment.rs`: the delay line and the lag and polarity estimate. Pure maths, tested.
- `src/lib.rs`: the parameters, the stereo layout, the constant latency and the `process` loop.
- `src/main.rs`: the standalone entry point.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. Size the delay lines in `initialize`.
- **Latency is constant:** it's reported once, in `initialize`, and no parameter may change it. A control that changed the latency would need a restart in CLAP hosts (`docs/design.md`, decision 1).
- **No NaNs or denormals out:** non-finite input is treated as silence.
- **Saved identities are permanent:** the parameter `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID` and, once added, the AU codes and installer identifiers. Renaming one breaks every saved session.
- **GPL-3.0-or-later:** the project's licence. A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests. Auto-merge is on for pull requests that pass the checks.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label. Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
