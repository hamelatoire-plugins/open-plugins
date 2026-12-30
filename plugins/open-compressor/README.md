# Open Compressor

A compressor in the style of a stock DAW compressor, in VST3 and CLAP formats (plus Audio Unit
and AUv3 on macOS), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui.

<img src="docs/screenshots/plugin.png" alt="Open Compressor on a drum loop with the Drum Bus Glue preset: the transfer curve with the level dot on it, four seconds of gain reduction over the input level, and input, gain reduction and output meters. Under them, a row with the character and its saturation, a row of knobs from compression to mix with AUTO switches beside release and makeup, then a slim row with the detector and the sidechain" width="760">

The picture shows the next release. The last one, v0.8.0, has no Character, Saturation or Compression,
and not the four presets named after a character.

- **Every control in one window:** the curve, the timing and the level in one row, and what the
  compressor listens to in a slimmer one under it.
- **Characters** (in the next release): Clean, Optical, FET, VCA and Valve, each with its own knee,
  attack, release and harmonics ([ADR 0023](docs/adr/0023-characters.md)). **Saturation** sets how much
  of the harmonics there is.
- **Compression** (in the next release): one knob that compresses more while the loudness stays about
  the same.
- **Factory presets** in the header: Vocal Leveler, Drum Bus Glue, Punchy Snare,
  Parallel Smash, Bass Control, Gentle Master, Peak Catcher, Optical Voice, FET Drums, VCA Punch and
  Valve Glue. A preset sets every control
  except the external sidechain and Listen, goes through the host so it can be undone, and
  the menu shows "Custom" once you move a knob.
- **User presets** in the same menu: Save the current settings under a name, load them later
  and delete them. They're JSON files in `Documents\Hamelatoire\Open Compressor\Presets` on
  Windows and Linux (`~/Library/Audio/Presets/Hamelatoire/Open Compressor/Presets` on macOS),
  so you can copy or share them. The Folder button opens the folder. See
  [ADR 0015](docs/adr/0015-user-presets.md).
- **Threshold** from -60 to 0 dB, **Ratio** from 1:1 to **∞:1**, and a **soft Knee** up to
  24 dB wide.
- **Attack** from 0.05 to 250 ms and **Release** from 5 ms to 2.5 s, or **Auto release**,
  which recovers fast from short peaks and slowly from sustained compression.
- **Peak** or **RMS** detection.
- **Makeup** gain, or **Auto makeup** worked out from the curve.
- **Mix** of the compressed sound with the dry one, for parallel compression.
- **Stereo link** from 0 % (each side on its own) to 100 % (the same gain reduction on both).
- An **external sidechain** input (route a track to it in your host), with a **sidechain
  high-pass filter** from 20 Hz to 1 kHz and **Listen** to hear it.
- **Lookahead** up to 10 ms, reported to the host as latency. A new value takes effect when the host
  restarts the plugin, which it is asked to do ([ADR 0017](docs/adr/0017-latency-changes-only-in-activate.md)).
- An **update notice**, off until you turn it on in the Updates menu
  ([ADR 0019](docs/adr/0019-update-notice.md)). It never downloads or installs anything.
- **Keyboard control:** Tab to a knob, then arrows or Page Up and Down (Shift for fine steps).
- A **transfer curve** with the detector's level moving along it (drag it up or down to set the
  threshold), **input and output meters**, a **gain reduction meter** and a four-second
  **gain reduction graph** over the input's level.
- Mono or stereo. Drag the corner to resize the window. Drag a knob up or down to turn it, hold
  Shift for fine steps, and double-click to reset it.

## How it works

The Clean compressor is feed-forward and works in decibels: the sidechain (the input itself, or the
external one) passes the optional high-pass filter, the detector measures its level (peak, or
RMS over 10 ms), the stereo link blends the channels' levels, the gain computer's soft-knee
curve turns the level into a gain reduction, and the attack and release smooth that gain
reduction before it's applied to the audio, delayed by the lookahead. Each of those steps is
its own module in [`src/dynamics/`](src/dynamics) or the family's shared
`crates/dynamics`, with its own tests;
[`src/compressor.rs`](src/compressor.rs) wires them together. The other characters change some of those steps
([ADR 0023](docs/adr/0023-characters.md)). Everything is allocated before
playback starts, so the audio thread never allocates.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle compressor --release
```

This writes `target/bundled/Compressor.vst3` and `Compressor.clap`. On Windows, copy them to
`C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS (universal:
Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are attached to each run
as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`,
`.claude/`, `.github/workflows/pages.yml` or any `.md` file) skips the build steps, so its
required checks pass at once.

The macOS build also has `Compressor.component`, an Audio Unit for Logic, GarageBand and other
hosts that only load Audio Units. It's the CLAP wrapped with
[clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP inside it, so it works
on its own. To build it and the macOS package on a Mac, run
`scripts/plugin_installers.py macos --crates compressor --out target/installers` after
`cargo xtask bundle-universal compressor --release`, both from the repository's root. CI checks it with
Apple's `auval`.

The same script also builds `Compressor AUv3.app`, the AUv3 version (needs Xcode). Put it in
`/Applications` and open it once so macOS lists it
([ADR 0020](docs/adr/0020-auv3-through-clap-wrapper.md)).

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag with
`xattr -dr com.apple.quarantine` on each bundle.

There's also a standalone app:

```sh
cargo run --release --bin compressor-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to compress it. If
WASAPI complains about the buffer size, pass `--sample-rate` and `--period-size` to match the
interface, such as `--sample-rate 44100 --period-size 1024`. The standalone can't report its
latency or restart itself, so it runs without lookahead, and its CPAL backends have no sidechain input.

### Installing on Windows with the wizard

Download `open-compressor-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-compressor/releases/latest) and run
it. It asks for administrator rights, then has a checkbox for each format: VST3 goes to
`C:\Program Files\Common Files\VST3` and CLAP to `C:\Program Files\Common Files\CLAP`. Run it
again to update. The installer isn't signed, so SmartScreen may warn about it. Choose
"More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6,
bundle the plugin, then run the shared packaging script from the repository's root:

```powershell
cargo xtask bundle compressor --release
python scripts/plugin_installers.py windows --crates compressor --out target/installers
```

It writes the installer to `target/installers/open-compressor/`.

### Installing on macOS with the installer

Download `open-compressor-<version>-macos.pkg` from the
[latest release](https://github.com/hamelatoire-plugins/open-compressor/releases/latest) and open it.
Choose **Customize** to untick formats. The plugin (universal: Apple Silicon and Intel) goes to
`/Library/Audio/Plug-Ins/VST3`, `.../CLAP` `.../Components` (the Audio Unit), and the AUv3 app to `/Applications`,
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
pkgutil --pkgs | grep com.hamelatoire.open-compressor
sudo pkgutil --forget com.hamelatoire.open-compressor.vst3   # and .clap, .au, .auv3
```

To build the package yourself on a Mac, run the same script as for the Audio Units, above. It writes
the package to `target/installers/open-compressor/`. See
[ADR 0014](docs/adr/0014-macos-installer-with-pkgbuild.md).

### Installing on Linux with a package

Download the package for your distribution from the
[latest release](https://github.com/hamelatoire-plugins/open-compressor/releases/latest):

- Debian and Ubuntu: `open-compressor-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-compressor-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-compressor-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

The packages install the plugin system-wide, to `/usr/lib/vst3/Compressor.vst3` and
`/usr/lib/clap/Compressor.clap`, which hosts scan by default. Install a newer one to update, and
remove it with your package manager (`open-compressor`). The packages aren't signed yet.

Without root, copy `Compressor.vst3` to `~/.vst3` and `Compressor.clap` to `~/.clap` from the zip
instead. If you have both, your host may list the plugin twice.

To build the packages yourself, bundle the plugin, then run
`scripts/plugin_installers.py linux --format deb --crates compressor --out target/installers` from the
repository's root, with `rpm` or `arch` for the other formats. Each needs its distribution's tool:
`dpkg-deb`, `rpmbuild` or `makepkg`, which won't run as root. On ARM64, add `--arch aarch64`. See
[ADR 0009](docs/adr/0009-release-label-on-the-pull-request.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains,
then opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
