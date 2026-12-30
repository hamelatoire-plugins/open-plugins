# Open Phase Alignment

A phase and polarity alignment plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui: it lines up two signals in time, polarity and the phase of the lows, for two mics on one source or a DI and an amp. `docs/design.md` records the decisions and what's still open. `docs/adr/` holds the ADRs; read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test -p phase_alignment --lib           # alignment maths and plugin tests
cargo xtask bundle phase_alignment --release  # target/bundled/PhaseAlignment.vst3 and .clap
cargo run --release --bin phase-alignment-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes on real bass (a DI and an amp, or two mics on a cabinet): the tests check lag, polarity, phase and stability, not how it sounds.

## Where things are

- `src/alignment.rs`: the delay line, `AllPass`, which turns the phase of the lows (ADR 0002), and `Search`, which finds the lag and polarity a little with every sample (ADR 0001). Pure maths, tested.
- `src/lib.rs`: the parameters, what Auto found, the constant latency, the fade between settings and the `process` loop. Its tests are in `src/tests.rs`.
- `src/view.rs`: what the audio thread tells the window, through atomics only. `src/editor.rs`: the window.
- `src/main.rs`: the standalone entry point.

## Rules the code depends on

- **The search does a fixed share of its work per sample** (ADR 0001), so it never depends on the block size (`the_block_size_never_changes_the_search_or_the_sound`).
- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. Size the delay lines in `initialize`.
- **Latency is constant:** it's reported once, in `initialize`, and no parameter may change it. A control that changed the latency would need a restart in CLAP hosts (`docs/design.md`, decision 1).
- **Phase at 0 is bit exact** (`no_turn_is_bit_exact_whatever_the_frequency_even_after_one`).
- **No NaNs or denormals out:** non-finite input is treated as silence.
- **The README's picture:** `docs/screenshots/plugin.png` is the picture `phase` that `every_control_is_reached_from_the_keyboard_at_the_smallest_size` saves in the folder `LOOK_PICTURES` names.
- **Saved identities are permanent:** the parameter `#[id]`s, the persisted field `found`, `CLAP_ID`, `VST3_CLASS_ID` and, once added, the AU codes and installer identifiers.
