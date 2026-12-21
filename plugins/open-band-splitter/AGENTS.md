# Open Band Splitter

A three-band splitter (VST3 and CLAP) in Rust with nice-plug. Read `docs/adr/` before changing
what an ADR covers; an ADR marked `proposed` isn't built on `main` yet.

- `src/crossover.rs` is copied unchanged from Open Multiband Compressor. A fix goes there too.
- The parameter IDs and the CLAP and VST3 IDs are saved by hosts: never rename them, add new
  ones beside the old ones.
- `process` allocates nothing and never locks. Keep the NaN and denormal guards in `process`.
- Zero latency: nothing here adds any. Keep it that way.
- Commit with the GitHub noreply address. Stage files by exact path.
