# Open Doubler

A doubler for voices and guitars, in VST3 and CLAP formats (plus an Audio Unit on macOS), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

![Open Doubler's window: the take and its copies in the stereo field, and the controls of each copy](docs/screenshots/plugin.png)

## What it does

It adds up to four copies of a take, each a little late, a little out of tune and in its own place, so one take sounds like several. The timing and the pitch of each copy drift at random, as a second take would.

The take itself stays where it is, untouched, with no latency.

In the picture, drag a copy to move it: left and right for its pan, up for later. Drag the small handle on its ring sideways to detune it, and up or down for its level. The mark beside each copy shows where its timing is now, and the needle inside it its pitch.

Mono, stereo, or a mono take on a stereo track.

## Controls

Each of the four voices has:

| Control | Range | What it does |
| --- | --- | --- |
| **Voice** | On or off | Turns the copy on. The first two start on |
| **Delay** | 10 to 100 ms | How far behind the take it is |
| **Detune** | −100 to +100 cents | How far out of tune it is. 100 cents is a semitone |
| **Level** | −30 to +6 dB | How loud it is |
| **Pan** | Left to right | Where it is |

All the voices share:

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Timing** drift | 0 to 20 ms | 3 ms | How far each copy wanders from its delay, either way |
| **Pitch** drift | 0 to 30 cents | 5 cents | How far each copy wanders from its detune, either way |
| **Low cut** | 20 Hz to 1 kHz | 120 Hz | Leaves the low end to the take |
| **High cut** | 1 to 20 kHz | 12 kHz | Takes the top end off the copies, so they sit behind the take |
| **Dry** | Off, or up to +6 dB | 0 dB | The take itself. Turn it off on a send |
| **Voices** | −24 to +12 dB | 0 dB | All the copies together |

Hold Shift for fine steps, and double-click to reset. Eight factory presets start you off, and you can save your own. A preset leaves **Dry** and **Voices** where you put them.

## Good to know

- **In mono,** the copies are added to the take, so held notes swell and dip a little as they move. The detune and the drift keep any one frequency from staying hollow. With both at zero, the notches stand still.
- **A detuned copy moves around its delay,** by up to 8 ms. That's how it stays out of tune without getting later and later.
- **Large detunes** are for effects. Past half a semitone, some attacks can be heard twice.
- **The copies are made from the take in mono,** so a stereo take keeps its width in the dry sound only.
- **A bounce matches what you heard** if both start at the same place in the song. The drift is the same at each bar, every time.
- The update check is off by default. Turn on **Check for updates** in the **Updates** menu, and at most once a day the plugin asks GitHub for the latest release, sending your IP address and the plugin's version. It only links to the release page.

![Four loose copies around the take](docs/screenshots/small-group.png)

## Building

From the root of the repository:

```sh
cargo xtask bundle -p doubler --release
```

This writes `target/bundled/OpenDoubler.vst3` and `OpenDoubler.clap`. There's also a standalone app:

```sh
cargo run -p doubler --release --bin doubler-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

The shared scripts build the Audio Unit, the installers for Windows and macOS and the Linux packages: [`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p doubler --lib
```

How the copies are detuned and what that does to attacks, how they drift, and what the starting sound does in mono are in [`docs/adr/`](docs/adr/).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
