# Open Granular Delay

A granular delay plugin (VST3 and CLAP) in Rust with nice-plug. The design is in `docs/adr/0002-granular-delay-design.md`: read it before changing what it covers. An ADR marked `proposed` isn't built on `main`.

- Keep the low end solid: grains at least 80 ms, a low cut in the feedback, a 25 Hz high-pass on the wet path. Track down to 25 Hz.
- Mix at 0 is a bit-exact bypass; zero latency at every setting.
