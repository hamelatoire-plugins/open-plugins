# Open Formant Shifter

A formant shifter and harmoniser for bass (VST3, CLAP and Audio Unit), in Rust, built with nice-plug and egui.

**Status: skeleton.** This repository is the template of Open Pitch Shifter, renamed. It runs the granular shifter as it is. The formant control and the harmoniser are not built yet.

The design, the options considered and the plan are in [`docs/adr/0015-formant-shifter-and-harmoniser-design.md`](docs/adr/0015-formant-shifter-and-harmoniser-design.md).

## Build and test

```sh
cargo test --lib
cargo xtask bundle formant_shifter --release    # target/bundled/
```

Installers, the Audio Unit and the release workflow are not in this skeleton. They come with new identities (see the design note), so the plugin doesn't install over Open Pitch Shifter.

## Licence

GPL-3.0-or-later (see [COPYING](COPYING)).
