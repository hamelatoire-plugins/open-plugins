# Open Convolution Reverb

A convolution reverb with built-in rooms, that also loads any WAV impulse response (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. It started from Open IR Loader: the convolution, the loading, the filters and the editor were copied from it. Pre-delay, Decay and Width (ADR 0012), Size and Damping (ADR 0013), and the built-in rooms (ADR 0014), are its own. `README.md` covers what it does today and how to build it. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. ADR numbers 0006 and 0007 are unused.

## Commands

```sh
cargo test -p convolution_reverb --lib                                      # loading, filters and allocation tests
cargo test -p convolution --release --lib -- --ignored --nocapture          # CPU use on average and in the worst buffer
cargo xtask bundle -p convolution_reverb --release                          # target/bundled/ConvolutionReverb.vst3 and .clap
cargo run -p convolution_reverb --release --bin convolution-reverb-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the convolution or the loading on real material through real room, plate and hall files: the tests check the numbers, not the sound.

## Where things are

- `crates/convolution`, at the root and shared with the other plugins that play impulse responses: `convolver.rs`, the zero-latency partitioned convolution, and `spread.rs`, its larger partitions with their work spread out (ADR 0003); `engine.rs`, an `Engine` per loaded response, the partition size, and the `Mailbox` that hands engines to the audio thread and back (ADR 0004); `ir.rs`, WAV reading, resampling, shaping, peaks and frequency response.
- `src/loader.rs`: reads the file or has the built-in room worked out, caches it, applies Size, Decay, Damping, Start, Length and Normalize, posts the engine and fills the editor's `Status` (ADR 0004).
- `src/decay.rs`: the response's reverb time and Decay. `src/damping.rs`: Damping (ADR 0013). `src/rooms.rs`: the built-in rooms, halls and plates (ADR 0014). `src/frames.rs`: the overlapping frames both use. `src/predelay.rs`: the delay line before the convolution (ADR 0012).
- `src/filters.rs`: Low cut and High cut. `src/lib.rs`: parameters, the saved file path (ADR 0005), the engine swap and crossfade, and `process`. `src/editor.rs`: the window; its file dialog is `crates/file-picker`, at the root.
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `site/`: the website, whose download links `download.js` points at the newest release. Its screenshots are the README's, in `docs/screenshots/`: `plugin.png`, which `a_built_in_room_is_chosen_from_the_menu` draws as `convolution-reverb-room`, and `convolution-reverb-room-menu` for `rooms-menu.png`.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0009), the Windows wizard (ADR 0008), the macOS package (ADR 0010) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0011) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** never allocate, free or lock on the audio thread. Engines are built by the loader and handed over through the `Mailbox`; the audio thread retires old ones instead of dropping them. `assert_process_allocs` fails debug builds that allocate in `process`, and `processing_never_allocates` makes the same check in the tests; keep it passing.
- **No latency:** the direct head covers exactly the one block of delay the FFT tail needs, and each larger partition size starts two of its partitions in (ADR 0003). Changing the split or a partition size means keeping `matches_direct_convolution`, `long_responses_match_direct_convolution`, `every_partition_size_keeps_its_place` and `unit_impulse_passes_the_input_through` passing; if a change adds latency, report it to the host with `set_latency_samples`.
- **Only the loader and the editor lock `Status` and the file cache.** The audio thread reads parameters and the mailbox, nothing else that's shared.
- **Saved identities are permanent:** the parameter `#[id]`s, the `ir-path` persisted field, the built-in rooms' paths and, from the first release, their sound (ADR 0014), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifiers (ADR 0009), the installer's `AppId` (ADR 0008), the macOS package identifier (ADR 0010) and the Linux package name (ADR 0011).
