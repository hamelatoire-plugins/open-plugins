# Open Limiter

A brickwall limiter plugin (VST3 and CLAP, plus an Audio Unit and an AUv3 on macOS) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p limiter --lib           # ceiling, true-peak, latency, link and loudness tests
cargo xtask bundle limiter --release  # target/bundled/OpenLimiter.vst3 and .clap
cargo run --release --bin limiter-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the envelope or release on real mixes too: the tests check the ceiling and the latency, not how it sounds.

## Where things are

- `src/limiter.rs`: the limiter: requests, hold, release, moving average and delay (ADR 0003 to 0006).
- `src/true_peak.rs`: the BS.1770 4x true-peak interpolator, from Open Loudness Meter (ADR 0004).
- `src/meter.rs`: the BS.1770 loudness meter, from Open Loudness Meter (ADR 0007). Its filter is `crates/k-weighting`, at the root.
- `src/presets.rs`: the factory presets and what they keep (ADR 0012).
- `crates/presets`: user presets, shared by the family (ADR 0014).
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0011), the AUv3 (ADR 0016), the Windows wizard (ADR 0010), the macOS package (ADR 0013) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0015) from (root ADR 0015).
- `src/lib.rs`: parameters, latency reporting and what the editor reads. `src/editor.rs`: the window.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.

## Rules the code depends on

- **No overs:** every value the moving average sees for a sample must be at most that sample's request (ADR 0003). The hold length, average length and delay in `Limiter::process_frame` and `Limiter::latency` are tied together; change one and the others follow. `sample_peaks_never_pass_the_ceiling` and `true_peak_never_passes_the_ceiling` must keep passing.
- **The reported latency is the real one:** `latency_matches_the_lookahead` checks that an impulse comes out exactly `latency()` samples later. The plugin tells the host whenever the lookahead or the true-peak mode changes, through `latency_changed` in `process`: CLAP allows `set_latency_samples` only in `activate` (`a_latency_change_while_processing_restarts_a_clap_host`).
- **Real-time safe `process`:** allocate every buffer when the sample rate is set, and never lock on the audio thread.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `user-preset` persist ID, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's and AUv3's codes and identifiers (ADR 0011, ADR 0016), the installer's `AppId` (ADR 0010), the macOS package identifier (ADR 0013) and the Linux package name (ADR 0015). User preset files are saved identities too: their `values` are keyed by parameter `#[id]`s.
