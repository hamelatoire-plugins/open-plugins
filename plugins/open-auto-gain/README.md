# Open Auto Gain

A free auto gain plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug. It keeps the level after a pedal as loud as the signal before it, so turning a drive, an amp or a fuzz on changes the tone and not the volume. It's the auto gain from [Open Bass Pedalboard](https://github.com/hamelatoire-plugins/open-bass-pedalboard), as a plugin of its own.

**Status:** skeleton. The level law and its tests are in place; the editor, the installers and the Audio Unit are not yet. See [ADR 0001](docs/adr/0001-port-of-the-pedalboards-auto-gain.md).

## Building

```sh
cargo test --lib                                  # the law and the plugin's processing tests
cargo xtask bundle auto_gain --release            # target/bundled/AutoGain.vst3 and .clap
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
