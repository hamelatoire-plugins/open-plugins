# Open Cabinet Simulator

A bass cabinet simulator plugin (VST3 and CLAP) with no impulse response to load. It is the built-in
cabinet from Open Bass Pedalboard (ADR 0040), as a plugin of its own.

Choose a speaker (8x10, 4x10, 1x15, 2x12), an enclosure (ported or sealed) and a mic position
(on-axis or off-axis, near or far), then set Mix and Level.

**Status: skeleton.** The DSP is the pedalboard's, unchanged, with unit tests. There is no editor
yet, and the design values are not yet checked against a measured cabinet or listened to on a real
bass (see the pedalboard's ADR 0040, "Next steps").

## Build

```sh
cargo test --lib
cargo xtask bundle open-cabinet-simulator --release
```

Licence: GPL-3.0-or-later.
