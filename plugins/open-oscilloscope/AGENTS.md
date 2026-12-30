# Open Oscilloscope

An oscilloscope plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. It draws the shape of the wave, held still by the pitch, a level or the song's tempo, with the sidechain over the track. Read [ADR 0001](docs/adr/0001-hold-the-waveform-still.md) before changing what it covers.

## Commands

```sh
cargo test -p oscilloscope --lib              # the triggers, the drawing, the window and the plugin
cargo xtask bundle -p oscilloscope --release  # target/bundled/OpenOscilloscope.vst3 and .clap
cargo run -p oscilloscope --release --bin oscilloscope-standalone -- --input-device ""
```

The tests draw the whole window, and save pictures of it in the folder `LOOK_PICTURES` names. Look at a change in a host too: the standalone has no sidechain and no song.

## Where things are

- `src/feed.rs`: what the audio thread does. `Clock` says where each sample is in the song, and `Ring` hands the samples over.
- `src/view.rs`: what the window does with them, from the ring to a `Picture`.
- `src/hold.rs`: `LevelTrigger` and `PitchHold`, which choose where a picture starts.
- `src/sweep.rs`: `Sweep`, the picture of a few beats.
- `src/history.rs`: the window's own copy of the last seconds, and the line drawn from it.
- `src/editor.rs`: the window. `src/lib.rs`: the parameters and `process`. `src/tests.rs`: the plugin and its picture together.

## Rules the code depends on

- **The sound is never changed:** it passes bit for bit, with no latency, and only what isn't a number becomes silence (`the_sound_passes_bit_for_bit_however_it_is_set`).
- **`process` only copies:** it never allocates or locks, and only it writes `Ring`. Choosing and drawing belong in the window.
- **The track and the sidechain of a frame are one atomic value,** so they're always drawn in time (`the_sidechain_is_drawn_in_time_with_the_track`).
- **`LevelTrigger` hears every sample in order,** so neither the block size nor the frame rate changes what it finds (`a_held_note_stands_still_at_every_rate_and_block_size`).
- **No peak is averaged away** (`one_sample_is_never_lost_at_any_range`).
- **Saved identities are permanent** once it's released: the parameter `#[id]`s, the `Hold`, `Source`, `Slope`, `Beats` and `Channel` variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, and the identities in `packaging.toml`.
