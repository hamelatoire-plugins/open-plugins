# Open Bass DI Preamp

A bass DI preamp with two voicings, a sweepable mid and a clean blend, in VST3 and CLAP formats
(plus an Audio Unit on macOS), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

<img src="docs/screenshots/plugin.png" alt="Open Bass DI Preamp with the Mid Push preset: a graph of the clipper's curve, a graph of the tone with a lift at 700 Hz and the low cut dashed under it, the input and output meters, and the knobs for the drive, the tone and the output" width="720">

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

## What it does

It gives a bass recorded straight into the interface the drive and tone of a preamp, from nearly
clean to heavily driven, and can mix the untouched bass back in so the low notes stay solid. It's
the DI preamp of [Open Bass Pedalboard](../open-bass-pedalboard) as a plugin of its own, with a mid
that sweeps.

- **Factory presets**, seven of them, and **user presets**, saved as JSON files in
  `Documents/Hamelatoire/Open Bass DI Preamp/Presets` (`~/Library/Audio/Presets/Hamelatoire/...` on
  macOS).
- Graphs of the clipper and of the tone, and input and output meters.

Mono or stereo. No latency. The window can be resized.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Drive** | 0 to 100% | 50% | The gain into the clipper, from 1x to 60x |
| **Voicing** | Tight or Valve | Tight | Tight adds odd harmonics only, and sounds harder. Valve adds even ones too, and sounds rounder |
| **Low cut** | Off, 90, 120 or 160 Hz | 120 Hz | Takes the lows out before the clipper, so low notes stay clear |
| **Grunt** | −12 to +12 dB | 0 dB | A shelf at 100 Hz: the body |
| **Mid** | −12 to +12 dB | 0 dB | A peak at **Mid freq** |
| **Mid freq** | 250 Hz to 1.5 kHz | 500 Hz | Where the mid peak sits |
| **Attack** | −12 to +12 dB | 0 dB | A peak at 1.8 kHz: fingers and pick |
| **Presence** | −12 to +12 dB | 0 dB | A shelf at 3 kHz: air and string noise |
| **Blend** | 0 to 100% | 0% | The clean bass in place of the driven one. At 100% the bass is untouched |
| **Level** | −24 to +12 dB | −12 dB | The level of the driven sound |
| **Bypass** | On or off | Off | Passes the bass through untouched |

## Good to know

- **It starts at about the level of the bass you give it,** and so do the presets, measured on our
  test bass line. More **Drive** makes it louder: turn **Level** down to match.
- **To start from the pedalboard's DI preamp pedal,** set **Level** to 0 dB. The other controls start
  where the pedal's do.
- **The low cut also thins the driven sound.** Turn **Blend** up to bring the clean lows back.
- The driven sound rolls off above 6 kHz, as through a bass cabinet. **Blend**'s clean bass doesn't.
- The clipper is anti-aliased but not oversampled, so very high notes at full drive can still alias
  a little.
- The update check is off by default. Turn on **Check for updates** in the **Updates** menu, and at
  most once a day the plugin asks GitHub for the latest release, sending your IP address and the
  plugin's version. It only links to the release page.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p open_bass_di_preamp --release
```

This writes `target/bundled/OpenBassDIPreamp.vst3` and `OpenBassDIPreamp.clap`. There's also a
standalone app:

```sh
cargo run -p open_bass_di_preamp --release --bin bass-di-preamp-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

The shared scripts build the Audio Unit, the installers for Windows and macOS and the Linux packages:
[`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p open_bass_di_preamp --lib
```

The decisions behind the design are recorded in [`docs/adr/`](docs/adr).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
