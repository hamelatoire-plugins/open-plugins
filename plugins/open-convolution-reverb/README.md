# Open Convolution Reverb

A convolution reverb that loads any WAV impulse response, in VST3 and CLAP formats, written in
Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui.

Status: skeleton. The convolution is [`crates/convolution`](../../crates/convolution/src/lib.rs),
shared with Open IR Loader, and the loader and filters are copied from
[Open IR Loader](https://github.com/hamelatoire-plugins/open-ir-loader) (`src/loader.rs`,
`src/filters.rs`). The reverb-specific controls
(pre-delay, tone, mix) are not built yet; see the plan.

## Licence

GPL-3.0-or-later (see COPYING).
