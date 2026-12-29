# Open Step Sequencer

A step sequencer for MIDI and samples, synced to the host's transport (VST3 and CLAP, plus an Audio Unit MIDI processor on macOS) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p step_sequencer --lib           # sequencer tests with a simulated transport
cargo xtask bundle step_sequencer --release  # target/bundled/<name>.vst3 and .clap
cargo run --release --bin step-sequencer-standalone -- --backend dummy --tempo 110
```

Check changes to the editor in a host or the standalone (`--backend dummy` plays without audio or MIDI devices), since the tests draw the window without one. Check changes to timing or MIDI routing in a real host too: hosts differ in how they report loops and route MIDI out of plugins.

## Where things are

- `src/sequencer.rs`: the timing engine: steps locked to the song position (ADR 0003), sounding notes and their note-offs (ADR 0005), chance (ADR 0007), ties and ratchets (ADR 0008). Its tests are in `src/sequencer/tests.rs`.
- `src/pattern.rs`: lanes, `PatternData`, the atomic `PatternBank` and its saved format (ADR 0004), and the Randomize, Clear and Shift tools.
- `src/rows.rs`: the rows of steps that play samples: their settings, steps and samples, the 32 MB limit and their saved format (ADR 0016). Its tests are in `src/rows/tests.rs`.
- `src/row_player.rs`: the rows' hits and their MIDI notes, on the `Stretch` that `Sequencer::run` returns, so they share the note line's timing (ADR 0016). Its tests are in `src/row_player/tests.rs`.
- `src/row_sampler.rs`: the rows' sound: which voice plays each hit, the chokes and fades, and the mix (ADR 0016). Its tests, in `src/row_sampler/tests.rs`, run the whole plugin.
- `crates/samples` and `crates/sample-voice`, at the root: decoding the rows' files and handing them to the audio thread, and one playing sample.
- `src/lib.rs`: parameters, MIDI in (transpose and thru, ADR 0009), MIDI out, the plugin type (ADR 0006) and what the editor and the audio thread hand each other (`Shared`). `src/tests.rs` runs the whole plugin on a simulated host.
- `src/editor.rs`: the window and the note line. `src/editor/rows_view.rs`: the sample rows, whose files load on a thread of their own (ADR 0016). Its tests, in `src/editor/rows_view/tests.rs`, click, drag and tab through the window, and save pictures of it too.
- `src/scale.rs`: scales and quantizing. `crates/notes`, at the root: note names.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0013), the Windows wizard (ADR 0012), the macOS package (ADR 0014) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0015) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** the sequencer's buffers are fixed-size arrays and the thru buffer is allocated in `Default`; never allocate or lock on the audio thread.
- **No hanging notes** (ADR 0005): every note-on must go through `Sequencer::play`, or `RowPlayer::play` for the rows, which record it until its note-off. Any new way for playback to stop or move (a new parameter, a new transport case) must release the sounding notes of both, and decide whether the rows' samples ring on or fade out (`RowSampler::fade_out_all`). `assert_no_hanging_notes` in the tests checks the balance; use it in new tests.
- **Timing comes from the song position** (ADR 0003): don't add a sample counter that runs on its own. The exact-sample test covers several sample rates, tempos, rates and block sizes; keep it passing.
- **Chance is deterministic** (ADR 0007): randomness on the audio thread comes from `hash(seed, step, purpose)`, with a purpose of its own for each use (the rows have 16 to 31), never from a generator that advances or from the clock.
- **No release before the rows are checked by hand:** in the hosts and by ear, as step 6 of ADR 0016 lists, because a release makes the rows' saved format permanent.
- **A row's colour is saved as a number:** never reorder `COLOURS` in `rows_view.rs`.
- **Old sessions replace everything:** nice-plug restores only the keys a state has, so a new persist key needs an empty value in `filter_state`, as `rows` has.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, the `#[persist]` keys `patterns` and `rows` and their formats (add fields with a default, don't rename them; `the_saved_format_is_pinned` holds the rows' names), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0013), the installer's `AppId` (ADR 0012), the macOS package identifier (ADR 0014) and the Linux package name (ADR 0015).
