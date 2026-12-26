# Open Test Tone

A test-tone and noise generator plugin (VST3, CLAP, and Audio Unit later) in Rust, built with
nice-plug. Read `docs/adr/0001-test-tone-and-noise-design.md` before changing what it covers.
An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib
cargo xtask bundle open_test_tone --release
```

## Where things are

- `src/generator.rs`: the sources (sine, sweep, white, pink) and their tests.
- `src/lib.rs`: parameters and the plugin. `process` runs the generator, or does nothing when off.
- `src/main.rs`: the standalone entry point.

## Rules

- **Real-time safe `process`:** allocate nothing and never lock in `process`.
- **Off is a bit-exact bypass:** when `on` is false, the buffer is not touched, except that a non-finite sample becomes silence (`conforms_to_the_family_rules`).
- **No latency:** none is reported, and no footswitch may change it.
- **Saved identities are permanent:** parameter `#[id]`s, enum `#[id]`s, the CLAP ID and the VST3 class ID. Rename none of them once released.
- **GPL-3.0-or-later:** a new dependency needs a GPL-compatible licence.
