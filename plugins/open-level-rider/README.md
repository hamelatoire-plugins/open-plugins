# Open Level Rider

A level rider for a voice, a bass or a solo, in VST3 and CLAP formats (plus an Audio Unit on macOS), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**[Download](https://hamelatoire-plugins.github.io/open-level-rider/#download)** the latest release for Windows, macOS and Linux.

![Open Level Rider's window: the loudness before and after against the target, the gain over the last 15 seconds, a fader that follows it, and the controls](docs/screenshots/plugin.png)

## What it does

It turns the track up and down as a hand on the fader would, so it stays on top of the mix without the sound of heavy compression. It follows whole phrases and leaves the notes inside them alone.

- **A set level:** it holds the track at the loudness you choose.
- **Above the mix:** send the rest of the mix, without this track, to the sidechain. It then holds the track at a set distance above it, and follows as the song gets louder and quieter.

In silence the gain stays where it is, so breaths and noise aren't turned up. A note that's ringing out isn't pushed up either. The window shows the last 15 seconds: the loudness coming in and going out, the target, and the gain, which is grey while it holds.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Hold the track at** | A set level or Above the mix | A set level | What the track is held at |
| **Target** | −40 to −6 LUFS | −20 LUFS | The loudness of the track, as the momentary reading of a loudness meter shows it |
| **Distance** | −20 to +20 LU | +3 LU | How far above the mix the track is held. Below zero, under it |
| **Range** | 0 to 18 dB | 6 dB | The furthest the gain goes, up or down |
| **Speed** | 1 to 40 dB/s | 10 dB/s | How fast it turns up. It turns down twice as fast |
| **Hold below** | −70 to −20 LUFS | −40 LUFS | While the track is quieter than this, the gain holds |

## Good to know

- Set **Hold below** between the breaths and the quietest phrase. The window draws it as a dashed line across the loudness.
- It has no lookahead, so a loud phrase after a quiet one starts a little too loud before it's turned down. Put a compressor after it to catch those starts.
- **Above the mix** waits until the sidechain has had sound. Until then the track passes through untouched, and the window says so. When the mix stops for a break, its last level counts.
- The gain starts at 0 dB each time the host restarts the plugin, which some do whenever playback starts.
- The update check is off by default. Turn on **Check for updates** in the **Updates** menu, and at most once a day the plugin asks GitHub for the latest release, sending your IP address and the plugin's version. It only links to the release page.

![The window above the mix, with the target following the sidechain](docs/screenshots/above-the-mix.png)

## Building

From the root of the repository:

```sh
cargo xtask bundle -p level_rider --release
```

This writes `target/bundled/OpenLevelRider.vst3` and `OpenLevelRider.clap`. There's also a standalone app, which has no sidechain:

```sh
cargo run -p level_rider --release --bin level-rider-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

The shared scripts build the Audio Unit, the installers for Windows and macOS and the Linux packages: [`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p level_rider --lib
```

How it measures the level and moves the gain, and why, is in [`docs/adr/0001-how-the-rider-moves.md`](docs/adr/0001-how-the-rider-moves.md).

## Releases

[Every release](https://github.com/hamelatoire-plugins/open-plugins/releases?q=open-level-rider) is built from this repository, by a release label on a merged pull request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
