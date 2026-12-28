# Tuner

A guitar and bass tuner plugin, in VST3 and CLAP formats (plus Audio Unit on macOS, and AAX for Pro Tools once it can be signed), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui.

<img src="docs/screenshots/plugin.png" alt="The tuner on standard guitar tuning, showing the A string 6 cents flat" width="480">

- Tunes anything from a 5-string bass's low B (31 Hz) up to the top of a guitar neck.
- Chromatic mode, or a preset tuning that shows which string you're on: standard, half step
  down, drop D, DADGAD, open G and 7-string guitar, and 4-string, 5-string and drop D bass.
- A needle from 50 cents flat to 50 cents sharp, plus a strobe that stands still when the
  string is in tune.
- Adjustable reference pitch (A4 from 415 to 466 Hz).
- Passes audio through with no added latency, or mutes the output while you tune.

## How it works

[`crates/pitch-detect`](../../crates/pitch-detect/src/pitch.rs) finds the pitch with the McLeod Pitch Method. It works out the normalized square
difference function with an FFT-based autocorrelation, then picks the first strong peak. That
finds the fundamental even when a harmonic is louder, which is common on bass. The frame is
2.5 periods of 25 Hz (4800 samples at 48 kHz), measured 60 times a second. A median of
recent readings keeps the needle steady.

Its `analyzer.rs` keeps the most recent frame and decides when to measure. `src/notes.rs`
turns frequencies into notes, cents and strings. `src/editor.rs` draws the display.
Measuring only happens while the plugin window is open, and every buffer is allocated
before playback starts, so the audio thread never allocates.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle tuner --release
```

This writes `target/bundled/Tuner.vst3` and `target/bundled/Tuner.clap`. On Windows, copy them
to `C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS
(universal: Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are
attached to each run as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`, `.claude/`,
`.github/workflows/pages.yml` or any `.md` file, such as this README or `AGENTS.md`) skips the
build steps, so its required checks pass at once.

The macOS build also has `Tuner.component`, an Audio Unit for Logic, GarageBand and other hosts
that only load Audio Units. It's the CLAP wrapped with
[clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP inside it, so it works
on its own. To build it and the macOS package on a Mac, run
`scripts/plugin_installers.py macos --crates tuner --out target/installers` after
`cargo xtask bundle-universal tuner --release`, both from the repository's root. CI checks it with
Apple's `auval`.

The macOS build also has `Tuner AUv3.app`, the same plugin as an AUv3 extension, for hosts that
load only AUv3. The script above builds it too, and needs Xcode itself.
Open the app once so macOS registers the extension (see ADR 0018).

## Update check

Off by default. Turn on **Check for updates** in the menu at the foot of the window, and the
plugin asks GitHub at most once a day for the latest release's `latest.json`. It sends your IP
address and the plugin's version, and nothing else. It never downloads or installs anything, and
it shows a line in the menu when a newer release is out (ADR 0015).

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag:

```sh
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/Tuner.vst3   ~/Library/Audio/Plug-Ins/CLAP/Tuner.clap ~/Library/Audio/Plug-Ins/Components/Tuner.component
```

There's also a desktop app that needs no DAW. It listens to a microphone or audio interface,
which you pick in its window:

<img src="docs/screenshots/app.png" alt="The desktop app reading a B, 5 cents sharp" width="420">

```sh
cargo build --release -p tuner-mic
```

This writes `target/release/tuner-mic` (`tuner-mic.exe` on Windows).

Each [release](https://github.com/hamelatoire-plugins/open-guitar-tuner/releases/latest) has it too:

- **Windows:** unzip `open-guitar-tuner-app-windows.zip` and run `tuner-mic.exe`. If SmartScreen
  warns, choose "More info", then "Run anyway".
- **macOS 11 or later:** unzip `open-guitar-tuner-app-macos-universal.zip` and move
  `Guitar Tuner.app` to Applications. It isn't notarized, so clear the quarantine flag with
  `xattr -dr com.apple.quarantine "/Applications/Guitar Tuner.app"`, then allow the microphone
  when asked.
- **Linux:** extract `open-guitar-tuner-app-linux.tar.gz` and run `./tuner-mic`.

The plugin also has its own standalone build:

```sh
cargo run --release --bin tuner-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to tune through it.

### AAX for Pro Tools

Pro Tools only loads AAX plugins, so there's an AAX build too: the CLAP wrapped with
clap-wrapper, like the Audio Unit. Releases don't include it yet. Building it needs Avid's AAX
SDK, and the retail Pro Tools only loads an AAX plugin after PACE's `wraptool` has signed it. The
signed plugin will ship in the release zips once the project has both. An unsigned build only
loads in Pro Tools Developer. See [ADR 0011](docs/adr/0011-aax-through-clap-wrapper.md).

Install `Tuner.aaxplugin` to:

- Windows: `C:\Program Files\Common Files\Avid\Audio\Plug-Ins`. The Windows AAX loads
  `Tuner.clap` from `C:\Program Files\Common Files\CLAP`, so install the CLAP too. The
  installer does both when it has the AAX.
- macOS: `/Library/Application Support/Avid/Audio/Plug-Ins`. The CLAP is inside the plugin.

To build it, download the AAX SDK from [Avid's developer site](https://developer.avid.com) and set
`AAX_SDK_ROOT` to its folder (the one holding `Interfaces/AAX.h`). Bundle the plugin, then run the
build script. It writes `target/aax/unsigned/Tuner.aaxplugin`. On Windows, you need Visual Studio
with the C++ workload, because clap-wrapper only builds AAX with MSVC:

```powershell
cargo xtask bundle tuner --release
./aax/build.ps1
```

```sh
cargo xtask bundle-universal tuner --release   # macOS
../../scripts/plugin_root.py open-guitar-tuner
./aax/build.sh
```

To sign it, `./aax/sign.ps1` or `./aax/sign.sh` runs `wraptool` with the PACE account, the
plugin's WCGUID and a code-signing certificate. Each script's header lists the environment
variables it reads. The signed plugin goes to `target/bundled/` in this folder. For an installer that
offers it, copy it to `target/bundled/` at the repository's root before building the installer.

CI builds the AAX only when the repository has the secret `AAX_SDK_URL`, a private download of
the SDK zip. It signs the AAX and adds it to the release only when the signing secrets are set
too. Without the signing secrets, the run has an unsigned AAX artifact, which isn't released.
Without `AAX_SDK_URL`, the AAX steps are skipped.

### Installing on Windows with the wizard

Download `open-guitar-tuner-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-guitar-tuner/releases/latest) and run it. It asks for administrator rights, then has a
checkbox for each format: VST3 goes to `C:\Program Files\Common Files\VST3` and CLAP to
`C:\Program Files\Common Files\CLAP`. An installer built with a signed AAX also has an AAX
checkbox. Run it again to update. A host with the plugin loaded
locks its file, so close your DAW first or let the wizard close it. To remove the plugins, uninstall
Open Guitar Tuner from Settings > Apps > Installed apps.

The installer isn't signed, so SmartScreen may warn about it. Choose "More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6
(`choco install innosetup` or `winget install JRSoftware.InnoSetup`), bundle the plugin, then
run the shared packaging script from the repository's root:

```powershell
cargo xtask bundle tuner --release
python scripts/plugin_installers.py windows --crates tuner --out target/installers
```

It writes the installer to `target/installers/open-guitar-tuner/`.

### Installing on macOS with the installer

Download `open-guitar-tuner-<version>-macos.pkg` from the
[latest release](https://github.com/hamelatoire-plugins/open-guitar-tuner/releases/latest) and open it.
Choose **Customize** to untick formats. The plugin (universal: Apple Silicon and Intel) goes to
`/Library/Audio/Plug-Ins/VST3`, `.../CLAP` and `.../Components` (the Audio Unit), and from the next
release `Tuner AUv3.app` goes to `/Applications`: open it once so macOS lists the extension. The
installer asks for an administrator password. Open a newer one to update.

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
pkgutil --pkgs | grep com.hamelatoire.open-guitar-tuner
sudo pkgutil --forget com.hamelatoire.open-guitar-tuner.vst3   # and .clap, .au, .auv3
```

To build the package yourself on a Mac, run the same script as for the Audio Unit, above. It writes
the package to `target/installers/open-guitar-tuner/`. See
[ADR 0013](docs/adr/0013-macos-installer-with-pkgbuild.md). The script takes the bundle name from
`bundler.toml` and the version from `Cargo.toml`.

### Installing on Linux with a package

From the next release, each release has a package for each distribution family, on the
[latest release](https://github.com/hamelatoire-plugins/open-guitar-tuner/releases/latest):

- Debian and Ubuntu: `open-guitar-tuner-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-guitar-tuner-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-guitar-tuner-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

ARM64 has the same three, named `arm64` or `aarch64`. The plugins go to
`/usr/lib/vst3/Tuner.vst3` and `/usr/lib/clap/Tuner.clap`, where hosts look by default.
Installing needs root. Remove the plugin with the same package manager:
`sudo apt remove open-guitar-tuner`, `sudo dnf remove open-guitar-tuner` or `sudo pacman -R open-guitar-tuner`.

Without root, copy the bundles into `~/.vst3` and `~/.clap` from the zip instead. Then your host
may list the plugin twice if the package is installed too.

To build the packages yourself, bundle the plugin, then run
`scripts/plugin_installers.py linux --format deb --crates tuner --out target/installers` from the
repository's root, with `rpm` or `arch` for the other formats. Each needs its distribution's tool:
`dpkg-deb`, `rpmbuild` or `makepkg`, which won't run as root. On ARM64, add `--arch aarch64`. See
[ADR 0020](docs/adr/0020-linux-packages.md).

## Tests

```sh
cargo test --lib
```

The tests feed synthetic tones to the detector, including tones with a weak fundamental and
strong harmonics, and check the pitch to within a cent.

## Releases

To publish a [release](https://github.com/hamelatoire-plugins/open-guitar-tuner/releases), add a label to
the pull request before merging it:

| Label           | Example         |
| --------------- | --------------- |
| `release:patch` | 0.1.4 → 0.1.5   |
| `release:minor` | 0.1.4 → 0.2.0   |
| `release:major` | 0.1.4 → 1.0.0   |

A merge without one of these labels publishes nothing. The release has the VST3 and CLAP
bundles for Windows, Linux and macOS attached, and the Audio Unit in the macOS zip (plus the
signed AAX in the Windows and macOS zips, once CI can sign it). To publish a specific version, push a tag such as
`v0.2.0`. See [ADR 0008](docs/adr/0008-release-every-merge.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains, then
opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
