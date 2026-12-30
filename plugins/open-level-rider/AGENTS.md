# Open Level Rider

A level rider (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. It's unreleased. `README.md` covers the features and how to build it. Read the ADR in `docs/adr/` before changing what it covers.

## Commands

```sh
cargo test -p level_rider --lib
cargo xtask bundle -p level_rider --release      # target/bundled/OpenLevelRider.vst3 and .clap
cargo run -p level_rider --release --bin level-rider-standalone -- --input-device ""
```

## Where things are

- `src/rider.rs`: the engine: how loud the phrases are and how the gain follows (ADR 0001), with tests on made-up phrases.
- `src/lib.rs`: the parameters, `process`, and the history the window draws.
- `src/editor.rs`: the window. `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws it, and saves pictures of it in the folder `LOOK_PICTURES` names.
- `crates/k-weighting`, at the root: the loudness filter, shared with Open Loudness Meter and Open Limiter.
- `crates/look` and `crates/update-notice`, at the root: the window's look, and the opt-in update notice.
- `packaging.toml`: what the scripts in the root `packaging/` build the Audio Unit, the installers and the Linux packages from.

## Rules the code depends on

- **Nothing quiet is turned up:** the gain holds in silence, and rises only on a steady phrase. `silence_and_room_noise_hold_the_gain_where_it_is`, `a_breath_after_a_phrase_is_not_turned_up` and `a_note_that_rings_out_is_not_pushed_up` hold this.
- **It's a hand, not a compressor:** `the_shape_of_a_note_is_left_alone`.
- **A mix that stops doesn't take the track with it,** and with no mix at all the track passes untouched: `a_mix_that_stops_or_fades_does_not_take_the_track_with_it` and `with_no_mix_the_track_passes_untouched`.
- **Readings count samples across blocks,** and the gain moves on every sample, so no knob needs a smoother: `the_gain_never_jumps_even_when_every_knob_does`.
- **No latency,** and a range of 0 dB passes the track bit for bit.
- **Saved identities are permanent from the first release:** ADR 0002 lists them.

The tests measure levels and speeds, not the sound: listen to a change to the engine on a real voice and a real bass.
