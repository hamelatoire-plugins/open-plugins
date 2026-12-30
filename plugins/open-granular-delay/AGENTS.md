# Open Granular Delay

A granular delay plugin (VST3 and CLAP) in Rust with nice-plug. The design is in `docs/adr/0002-granular-delay-design.md`: read it before changing what it covers. An ADR marked `proposed` isn't built on `main`.

- `src/lib.rs`: the parameters and the plugin. `src/grains.rs`: the engine. `src/view.rs`: what the audio thread tells the window, through atomics only. `src/editor.rs`: the window. `docs/screenshots/plugin.png` is the picture `granular-delay` that `every_control_is_reached_from_the_keyboard_at_the_smallest_size` saves in the folder `LOOK_PICTURES` names. `crates/reverb-blocks` has its delay line and filters, and what the tests measure with.
- Keep the low end solid: grains at least 80 ms, a low cut in the feedback, a 25 Hz high-pass on the wet path. Track down to 25 Hz (`a_low_note_keeps_its_level`).
- Mix at 0 is a bit-exact bypass (`mix_zero_is_bit_transparent`); zero latency at every setting.
- The grains are averaged, never added up. Whatever adds level, such as panning and the make-up gain, stays outside the feedback (`feedback_dies_away_at_every_setting`).
- Saved identities (parameter ids, `CLAP_ID`, `VST3_CLASS_ID`) are permanent: add new ones beside the old.
