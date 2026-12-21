# Open Fuzz

A bass fuzz (VST3 and CLAP; an Audio Unit is planned) in Rust, built with nice-plug. It is the fuzz from Open Bass Pedalboard with a bias that sags with the note (its ADR 0036), anti-aliased clipping (ADR 0025 and ADR 0053 there) and a clean low end under the fuzz. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                # the fuzz's processing: bypass, finite output, bias
cargo xtask bundle open_fuzz --release          # target/bundled/OpenFuzz.vst3 and .clap
cargo run --release --bin fuzz-standalone -- --input-device ""
```

## Where things are

- `src/fuzz.rs`: the fuzz itself: the clipper and its antiderivative, the bias, the Tone and Blend, and `Fuzz::process`.
- `src/lib.rs`: the parameters, the plugin shell and the settings the fuzz takes.
- `src/dsp.rs`, `src/oversampling.rs` and `src/analogue.rs`: trimmed copies from Open Bass Pedalboard (its `src/dsp.rs`, `src/oversampling.rs` and `src/analogue.rs`). A fix goes there too, and the copies are trimmed to what the fuzz uses.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread.
- **Everything off is a bit-exact bypass:** with the footswitch off, `process` returns without touching the frame. Pedals start off.
- **No latency beyond the oversampler:** the 2x oversampler's 3 samples are the only latency, and they are not reported (as in the pedalboard, ADR 0078 there). The dry path is delayed to match, so the Blend stays comb-free.
- **No NaNs or denormals out:** non-finite input is treated as silence, and the outputs are flushed.
- **Saved identities are permanent:** the parameter `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, the AU's codes in `au/CMakeLists.txt` and the installer's `AppId`. Renaming one breaks every saved session or install, so add new ones beside the old ones.
- **Every effect is voiced for bass guitar:** keep the low end solid (the Blend, the DC block at 8 Hz) and track down to 25 Hz.
- **GPL-3.0-or-later:** the project's licence. A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests. A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label. Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
