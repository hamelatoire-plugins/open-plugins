# Open Looper

A tempo-synced looper (VST3 and CLAP) in Rust, built with nice-plug. `README.md` covers the controls
and the build. `docs/adr/` records why things are the way they are: read the ADR before changing what
it covers.

- `src/lib.rs`: the parameters and the plugin. `src/looper.rs`: the engine (ADR 0001), which knows
  nothing of nice-plug. `src/looper/layers.rs`: its memory, in two copies for undo (ADR 0002).
- `src/view.rs`: what the audio thread tells the window, through atomics only, and `src/editor.rs`: the window
  (ADR 0003). `docs/screenshots/plugin.png` is the picture `looper` that
  `every_control_is_reached_from_the_keyboard_at_the_smallest_size` saves in the folder `LOOK_PICTURES` names.
- **`process` allocates nothing and never locks.** The loop's memory is allocated and touched in `activate`
  (`processing_never_allocates_while_it_records_plays_overdubs_undoes_stops_and_clears`).
- **Every decision is made per sample,** from the song's position at that sample
  (`the_block_size_changes_nothing`). The conformance test plays too briefly to record a loop, so the
  engine's own tests hold this.
- **Nothing clicks:** a new way to start, stop or move the loop fades, and joins
  `nothing_clicks_however_the_loop_is_joined_stopped_moved_or_cleared`.
- **Without a playing loop the input passes through bit for bit**
  (`an_empty_looper_passes_the_input_through_bit_for_bit`).
- **Undo gives back the loop sample for sample,** so all writes to a finished loop go through `Layers::overdub`
  (`undo_is_exact_however_the_overdubs_overlap_and_the_song_jumps`).
- Latency is zero (ADR 0001).
- Saved identities (parameter and enum ids, `CLAP_ID`, `VST3_CLASS_ID`) are permanent: add new ones beside the old.
- GPL-3.0-or-later. Commit as the root `AGENTS.md` says, and stage files by exact path.
