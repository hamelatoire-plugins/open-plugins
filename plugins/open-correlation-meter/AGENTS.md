# Open Correlation Meter

A stereo correlation and true-peak meter plugin (VST3 and CLAP) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Rules the code depends on

- **Real-time safe `process`:** allocate in `activate`, never in `process`, never lock on the audio thread.
- **Audio passes through untouched:** the meter only listens. The one exception is a non-finite sample, which becomes silence (`conforms_to_the_family_rules`).
- **Saved identities are permanent:** `CLAP_ID` and `VST3_CLASS_ID` in users' projects, and any parameter `#[id]`s added later.
- **Correlation never returns NaN:** silence reads 0.
