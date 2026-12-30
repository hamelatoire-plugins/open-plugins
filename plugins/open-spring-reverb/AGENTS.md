# Open Spring Reverb

A spring reverb (VST3 and CLAP) in Rust, built with nice-plug. `README.md` covers the build.
`docs/adr/` records why things are the way they are: read an ADR before changing what it covers.
An ADR marked `proposed` isn't built on `main`.

- `src/lib.rs`: the parameters and the plugin. `src/spring.rs`: the engine (ADR 0002). `src/editor.rs`: the
  window, drawn with `crates/look`. `crates/reverb-blocks` has what
  it shares with Open Shimmer Reverb, and what the tests measure with.
- Keep the dry signal undelayed and unfiltered, and the low end of the wet signal cut (ADR 0001).
- The chain's allpasses and the springs' coupling are rotations, and every trip's gain is below 1, so
  the tail only falls, even while Tension moves (`the_springs_never_add_energy_however_the_tension_moves`).
- Decay is the RT60 from 200 Hz to 1 kHz (`the_tail_lasts_as_long_as_the_decay_says`).
- The window draws the echoes with the engine's own `echo_ms` and `echo_db`
  (`the_drawn_echoes_are_what_is_heard`). Change them with the chain, the trips and the filters.
- `process` allocates nothing and never locks. Mix 0 is bit-exact
  (`mix_zero_is_bit_transparent`).
- Saved identities (parameter ids, `CLAP_ID`, `VST3_CLASS_ID`) are permanent: add new ones beside the old.
- GPL-3.0-or-later. Commit as the root `AGENTS.md` says, and stage files by exact path.
- `docs/screenshots/plugin.png` is the picture `spring-reverb` that `every_control_is_reached_from_the_keyboard_at_the_smallest_size` saves in the folder `LOOK_PICTURES` names.
