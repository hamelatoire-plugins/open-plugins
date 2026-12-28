# Open Wave Editor

A wave editor and recorder plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui, modelled on FL Studio's Edison: it records its input into a sample in RAM, edits it with undo, shows a waveform and spectrogram, slices it and plays it back. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p wave-editor --lib           # edits, engine, files, spectrogram and editor helper tests
cargo xtask bundle wave-editor --release  # target/bundled/OpenWaveEditor.vst3 and .clap
cargo run --release --bin wave-editor-standalone -- --input-device ""
```

Check changes to the editor in the standalone or a host, since the tests only cover the logic. Record real material (a voice, a loop) and edit it while it plays.

## Where things are

- `src/sample.rs`: the `Sample`, every edit as a pure function, onset detection and the undo `History` (ADR 0003).
- `src/engine.rs`: `Shared` (what the audio thread and editor share), the `Ring`, the `Project` and the audio thread's `Engine` for recording and playback (ADRs 0004, 0005).
- `src/files.rs`: WAV files in and out, and `Store`/`SavedProject`, the sample saved with the session (ADR 0006).
- `src/spectro.rs`: the FFT and the spectrogram (ADR 0007).
- `src/lib.rs`: parameters and the plugin. `src/editor.rs`: the window, laid out as rows (ADR 0014), the commands (`Cmd`) that menus, buttons and keys all send (ADR 0013), and the helpers for markers and regions (ADR 0015).
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0011), the Windows wizard (ADR 0010) and the macOS package (ADR 0012) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never block. The audio thread only `try_lock`s the project (ADR 0004); don't add a blocking `lock()` there.
- **The editor keeps lock sections short:** it never holds the project lock across a dialog, a long loop or a redraw it could cache. Drawing reads caches keyed by the sample's version, the view and the size.
- **Edits go through `Project::edit`/`WaveEditor::edit`:** that pushes undo and keeps markers in step. A structural change (delete, paste insert, trim, speed) must move the markers.
- **No NaNs out:** non-finite input is recorded and played as silence.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, the `sample` persist key and the layout of `SavedProject` (ADR 0006), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifiers (ADR 0011), the installer's `AppId` (ADR 0010) and the macOS package identifier (ADR 0012).
