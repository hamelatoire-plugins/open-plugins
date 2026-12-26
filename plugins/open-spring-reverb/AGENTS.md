# Open Spring Reverb

A spring reverb (VST3 and CLAP) in Rust, built with nice-plug. `README.md` covers the build.
`docs/adr/` records why things are the way they are: read an ADR before changing what it covers.
An ADR marked `proposed` isn't built on `main`.

- `src/lib.rs`: the parameters and the plugin. `src/spring.rs`: the engine.
- Keep the dry signal undelayed and unfiltered, and the low end of the wet signal cut (ADR 0001).
- `process` allocates nothing and never locks. Mix 0 is bit-exact.
- Saved identities (parameter ids, `CLAP_ID`, `VST3_CLASS_ID`) are permanent: add new ones beside the old.
- GPL-3.0-or-later. Commit with the GitHub noreply address and stage files by exact path.
