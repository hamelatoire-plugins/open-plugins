# Open Step Sequencer

A step sequencer synced to your DAW, for playing a synth over MIDI and samples of your own, in VST3
and CLAP formats (plus Audio Unit on macOS), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui.

<img src="docs/screenshots/plugin.png" alt="Open Step Sequencer playing a 16-step pattern: the pattern slots, rate, swing, direction, seed, root, scale and channel along the top, the lanes and their lengths on the left, and a grid with the steps row, the pitch lane as bars with the note names under them and the tie row, with the playhead on step 10" width="720">

- Follows the host's **transport**: starts and stops with it, plays from wherever the song is,
  and follows loops, jumps and tempo changes. Every note lands on its exact sample.
- **1 to 64 steps**, at a **Rate** from 1/4 to 1/32, straight, triplet or dotted, with
  **Swing** from 50% (straight) to 75%.
- A lane per step setting: **Steps** (on or off), **Pitch** (±24 semitones from the **Root**,
  snapped to a **Scale**), **Velocity**, **Gate** (note length), **Chance**, **Ratchet** (1 to 8
  repeats within the step) and **Tie** (hold into the next step, legato into a new note).
- Each lane has its **own length**, so a 7-step melody over a 16-step rhythm makes a pattern
  that repeats after 112 steps.
- **Direction**: forward, reverse, ping-pong or random.
- **Chance** and the random direction follow a **Seed**: the same seed plays the same way every
  time from the same song position, so what you bounce is what you heard.
- **Sample rows**: up to 16 rows of steps beside the line of notes, each playing a WAV, AIFF or FLAC
  file of its own, as in a drum machine. Each row has a level, mute, solo, choke group and colour,
  and in each pattern its own length and its steps' velocity, pitch, chance and ratchet. The files
  are saved inside the session, up to 32 MB of them.
- Each row also sends a **MIDI note** on channel 10, from C2 up, to play a drum plugin. **Send
  MIDI** turns that off.
- **8 pattern slots**, switched by the **Pattern** parameter, which the host can automate.
- **MIDI transpose**: play a key and the pattern moves by its distance from the root. **MIDI
  thru** passes incoming MIDI on. **MIDI channel** 1 to 16.
- **Randomize**, **Clear** and **Shift** tools for the selected lane or every lane.
- No note is ever left hanging: stopping, jumping, switching pattern, bypassing or resetting
  sends a note-off for every note still sounding.
- **Updates**: an optional check for a newer release, off by default. When on, at most once a
  day, it asks GitHub for the latest release, and never downloads anything.

## Playing samples

<img src="docs/screenshots/rows.png" alt="The sample rows: seven coloured rows named Kick to Shaker, each with its file, mute, solo and length on the left and its steps on the right, and the selected row's sample, level, choke group and MIDI note at the bottom" width="720">

Click **Sample rows**, at the top right, then **+ Add row** and **Load sample…**. Click or drag across
the row's steps to turn them on and off, and press play in the host. The samples come out of the
plugin's own stereo output, so they need no synth. **◀** and **▶** go through the files in the
sample's folder, and **Play** lets you hear it on its own.

To change how steps play, pick **Velocity**, **Pitch**, **Chance** or **Ratchet** at the top, click a
row to open it, and draw. Rows in the same **choke** group cut each other, as a closed hi-hat cuts an
open one. The line of notes goes on playing: **Note line** and **Sample rows** only choose what's shown.

A file that can't be loaded is named in red on its row, with the reason. The row keeps the sample it
had.

**In Logic**, the plugin is a MIDI effect, which can't make sound. Put Open Pad Sampler in the
instrument slot below it: the rows play its first 16 pads.

## Playing a synth

The line of notes makes MIDI, not sound, so the plugin's MIDI output has to reach a synth:

- **Bitwig, Reaper:** put it before the synth on the same instrument track (Reaper: in the FX
  chain before the synth).
- **Ableton Live:** put it on a MIDI track, then on the synth's MIDI track set "MIDI From" to the
  sequencer's track (choose the plugin in the second menu) and monitoring to "In".
- **FL Studio:** load it in the Channel Rack, set an output port in its Wrapper settings, and set
  the synth's input port to the same number.
- **Logic Pro:** the Audio Unit is in the **MIDI FX** slot of a software instrument track.
- **Cubase, Studio One:** load it as an instrument and route its MIDI output to the synth's
  track input.

Press play in the host. Click or drag across the steps row to turn steps on and off, pick a
lane on the left to edit it as bars (drag to draw, right-click to reset a step), and set each
lane's length beside its name.

## How it works

The sequencer has no clock of its own: step `n` starts at `n` times the step length, in beats
of the song (plus swing on odd steps), and each lane plays its own step for `n`. Each block,
`src/sequencer.rs` finds the steps that start inside it and places them on the first sample at
or after their beat. Every note it starts stays in a list until its note-off is sent, which is
how stopping, jumping and switching patterns release everything. The patterns are stored as
atomics that the editor writes and the audio thread reads without a lock, and are saved with
the host's session.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle step_sequencer --release
```

This writes `target/bundled/StepSequencer.vst3` and `StepSequencer.clap`. On Windows, copy them
to `C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS (universal:
Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are attached to each run
as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`,
`.claude/`, `.github/workflows/pages.yml` or any `.md` file) skips the build steps, so its
required checks pass at once.

The macOS build also has `StepSequencer.component`, an Audio Unit MIDI processor for Logic. It's
the CLAP wrapped with [clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP
inside it, so it works on its own. To build it and the macOS package on a Mac, run
`scripts/plugin_installers.py macos --crates step_sequencer --out target/installers` after
`cargo xtask bundle-universal step_sequencer --release`, both from the repository's root. CI checks it with
Apple's `auval`.

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag with
`xattr -dr com.apple.quarantine` on each bundle.

There's also a standalone app, which plays along with its own transport at a tempo you choose:

```sh
cargo run --release --bin step-sequencer-standalone -- --tempo 110 --midi-output ""
```

An empty `--midi-output` lists the MIDI outputs. Pass one of the names to play a synth with it.

### Installing on Windows with the wizard

Download `open-step-sequencer-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-step-sequencer/releases/latest) and
run it. It asks for administrator rights, then has a checkbox for each format: VST3 goes to
`C:\Program Files\Common Files\VST3` and CLAP to `C:\Program Files\Common Files\CLAP`. Run it
again to update. The installer isn't signed, so SmartScreen may warn about it. Choose
"More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6,
bundle the plugin, then run the shared packaging script from the repository's root:

```powershell
cargo xtask bundle step_sequencer --release
python scripts/plugin_installers.py windows --crates step_sequencer --out target/installers
```

It writes the installer to `target/installers/open-step-sequencer/`.

### Installing on macOS with the installer

Download `open-step-sequencer-<version>-macos.pkg` from the
[latest release](https://github.com/hamelatoire-plugins/open-step-sequencer/releases/latest) and open it.
Choose **Customize** to untick formats. The plugin (universal: Apple Silicon and Intel) goes to
`/Library/Audio/Plug-Ins/VST3`, `.../CLAP` and `.../Components` (the Audio Unit),
so the installer asks for an administrator password. Open a newer one to update.

The package isn't signed or notarized yet, so macOS refuses to open it at first:

- **macOS 15 Sequoia and later:** click **Done**, open **System Settings → Privacy & Security**,
  scroll down to the message about the package and click **Open Anyway**, then confirm with your
  password.
- **macOS 14 and earlier:** Control-click (or right-click) the package in Finder, choose
  **Open**, then **Open** again in the dialog.

Plugins installed by the package aren't quarantined, so they load without the `xattr` step the
zip needs. If you copied the plugin to `~/Library/Audio/Plug-Ins` before, delete that copy so
your host doesn't list it twice. macOS has no uninstaller for packages: to remove the plugin,
delete its bundles from the folders above, then forget its receipts:

```sh
pkgutil --pkgs | grep com.hamelatoire.open-step-sequencer
sudo pkgutil --forget com.hamelatoire.open-step-sequencer.vst3   # and .clap, .au
```

To build the package yourself on a Mac, run the same script as for the Audio Unit, above. It writes
the package to `target/installers/open-step-sequencer/`. See
[ADR 0014](docs/adr/0014-macos-installer-with-pkgbuild.md).

### Installing on Linux with a package

Each release has a package for each distribution family, from the
[latest release](https://github.com/hamelatoire-plugins/open-step-sequencer/releases/latest):

- Debian and Ubuntu: `open-step-sequencer-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-step-sequencer-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-step-sequencer-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

The plugins go to `/usr/lib/vst3/StepSequencer.vst3` and `/usr/lib/clap/StepSequencer.clap`, where
hosts look by default. Installing needs root. Remove the plugin with the same package manager:
`sudo apt remove open-step-sequencer`, `sudo dnf remove open-step-sequencer` or
`sudo pacman -R open-step-sequencer`.

Without root, copy the bundles into `~/.vst3` and `~/.clap` from the zip instead. Then your host
may list the plugin twice if the package is installed too.

To build the packages yourself, bundle the plugin, then run
`scripts/plugin_installers.py linux --format deb --crates step_sequencer --out target/installers` from the
repository's root, with `rpm` or `arch` for the other formats. Each needs its distribution's tool:
`dpkg-deb`, `rpmbuild` or `makepkg`, which won't run as root. On ARM64, add `--arch aarch64`. See
[ADR 0015](docs/adr/0015-linux-packages.md).

## Tests

```sh
cargo test --lib
```

The tests drive the sequencer with a simulated transport and check every event's sample: step
timing at 44.1, 48 and 96 kHz, four tempos, five rates and block sizes from 1 to 4096 samples;
swing offsets; gate, tie and ratchet lengths; scale snapping and transpose; that chance plays
the same with the same seed whatever the block size or where playback started; that lanes of
different lengths drift apart; that stopping, jumping and changing channel leave no note
hanging; that the saved pattern bank restores exactly; and that processing never allocates.

## Releases

To publish a [release](https://github.com/hamelatoire-plugins/open-step-sequencer/releases),
add a label to the pull request before merging it:

| Label           | Example         |
| --------------- | --------------- |
| `release:patch` | 0.1.4 → 0.1.5   |
| `release:minor` | 0.1.4 → 0.2.0   |
| `release:major` | 0.1.4 → 1.0.0   |

A merge without one of these labels publishes nothing. The release has the VST3 and CLAP
bundles for Windows, Linux and macOS attached, the Audio Unit in the macOS zip, the Windows and macOS
installers, and the Linux packages (.deb, .rpm and Arch). To publish a specific version, push a tag such as `v0.2.0`. See
[ADR 0011](docs/adr/0011-release-label-on-the-pull-request.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains,
then opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
