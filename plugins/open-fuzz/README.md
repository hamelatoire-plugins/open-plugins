# Open Fuzz

A bass fuzz (VST3 and CLAP; an Audio Unit is planned): a transistor-style clipper whose bias sags with the note, anti-aliased clipping, a Tone control and a Blend that keeps the clean fundamental under the fuzz. Built with nice-plug.

**Status:** an early skeleton. The DSP and the plugin shell build; the editor and the installers are not built yet. See [docs/adr/0001-fuzz-from-open-bass-pedalboard.md](docs/adr/0001-fuzz-from-open-bass-pedalboard.md).

## Build

```sh
cargo test --lib
cargo xtask bundle open_fuzz --release
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
