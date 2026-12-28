# Open Formant Shifter

A granular pitch shifter for any sound (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. It's unreleased, and meant to become a formant shifter and harmoniser for bass. **It has no formant control and no harmoniser yet:** ADR 0015 is the design, and none of it is built. Today it runs Open Pitch Shifter's engine under its own name and identities, so don't describe it as shifting formants. `README.md` covers what it does today and how to build it. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. ADR numbers 0007 and 0008 are unused.

## Commands

```sh
cargo test -p formant_shifter --lib                    # shifter tests on synthetic tones and noise
cargo xtask bundle -p formant_shifter --release        # target/bundled/FormantShifter.vst3 and .clap
cargo run -p formant_shifter --release --bin formant-shifter-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the shifter on real material too (a voice, a chord, drums): the tests check pitch and level, not how natural it sounds.

## Where things are

- `src/shifter.rs`: the granular shifter (ADR 0003), Correlate and Jitter (ADR 0004) and the latency (ADR 0005). A copy of Open Pitch Shifter's: a fix goes there too, until ADR 0015's engine replaces it.
- `src/lib.rs`: parameters, MIDI control (ADR 0006), latency reporting and what the editor reads. `src/editor.rs`: the window. `src/presets.rs`: the factory presets (ADR 0011).
- `crates/presets`, at the root: user presets as JSON files (ADR 0013). `crates/notes`: note names.
- `src/pitch.rs`: the McLeod pitch detector from Open Auto Pitch, built only for the tests.
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `site/`: the website, with no download, since there is no release.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0010), the Windows wizard (ADR 0009), the macOS package (ADR 0012) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0014) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate every buffer in `Shifter::new`, and never lock on the audio thread. `processing_never_allocates` and the conformance test check it.
- **The latency is half a grain, the search radius and the interpolation margin** (ADR 0005). A grain may never read a sample that hasn't arrived; changing where grains start, the search radius or the interpolation means checking that bound. The plugin tells the host whenever Grain size changes, through `latency_changed` in `process`: CLAP allows `set_latency_samples` only in `activate` (`a_latency_change_while_processing_restarts_a_clap_host`).
- **No shift passes the input through:** `no_shift_passes_the_input_through_after_the_latency` checks it with Correlate on and off; a change to the window, the scheduling or the search must keep it passing.
- **Saved identities are permanent from the first release:** the parameter `#[id]`s, the `user-preset` persisted field, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifiers (ADR 0010), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0012) and the Linux package name (ADR 0014).
- **`Plugin::NAME` names the user presets' folder** (ADR 0013), so changing it loses them.
