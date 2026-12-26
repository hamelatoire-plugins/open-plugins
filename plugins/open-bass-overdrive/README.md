# Open Bass Overdrive

A bass overdrive whose low end stays dry, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug). A 4th-order Linkwitz-Riley crossover at
150 Hz sends the lows straight through and only the highs go into the clipper, so a low string
keeps its shape however hard the drive is pushed.

**Status:** skeleton. The DSP is ported from the bass pedalboard's overdrive (ADR 0072 there) and
has its tests; there is no editor yet, so the controls are the host's generic ones.

- **Drive**, **Tone**, **Lows** (how much dry low band sits under the clipped highs), **Level**
- **Thin** (an op-amp mid hump in the gain path, so the mids drive harder)
- **Overdrive** footswitch: off is a bit-exact bypass

Zero latency: the clipper uses first-order antiderivative anti-aliasing, not oversampling.

## Building

```sh
cargo test --lib
cargo xtask bundle open_bass_overdrive --release
```

## Where things are

- `src/overdrive.rs`: the pedal (crossover, clipper, tone, level) and its tests.
- `src/clip.rs`: the drive's clipper curve and its antiderivative.
- `src/analogue.rs`: the anti-aliasing helper (`Adaa`, `ln_cosh`).
- `src/dsp.rs`: biquads, the footswitch fade and the flush helper.
- `src/lib.rs`: parameters and the plugin wrapper.

The design is recorded in [`docs/adr/`](docs/adr). The helpers in `src/clip.rs`, `src/analogue.rs`
and `src/dsp.rs` are copies from the bass pedalboard, so a fix goes there too. The pedalboard's `dsp.rs` is now
[`crates/pedal-blocks`](../../crates/pedal-blocks/src/lib.rs).

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
