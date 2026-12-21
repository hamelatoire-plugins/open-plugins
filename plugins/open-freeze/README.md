# Open Freeze

A bass freeze plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug. Switching it on holds about a quarter-second of the note and loops it as a whole number of the note's periods, so a held bass note doesn't ripple. An octave layer reads the same loop an octave down or up.

Ported from the Open Bass Pedalboard's freeze pedal (ADR 0045 in that repository). This is a skeleton: the engine and parameters are in place, the editor is not yet built.

## Build

```sh
cargo test --lib
cargo xtask bundle freeze --release
```
