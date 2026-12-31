# Open Plugins Bundle

One installer for Windows, one for macOS and `.deb`, `.rpm` and Arch packages for Linux, each with every free, GPL plugin from [hamelatoire-plugins](https://github.com/hamelatoire-plugins). On Windows and macOS, tick the plugins and formats (VST3, CLAP, and Audio Unit on macOS) you want; the Linux packages install every plugin in VST3 and CLAP. All of them put the plugins where every host looks.

| Plugin | What it does |
|---|---|
| [Open Guitar Tuner](https://github.com/hamelatoire-plugins/open-guitar-tuner) | Guitar and bass tuner |
| [Open Loudness Meter](https://github.com/hamelatoire-plugins/open-loudness-meter) | EBU R128 loudness meter |
| [Open Spectrum Analyzer](https://github.com/hamelatoire-plugins/open-spectrum-analyzer) | Real-time spectrum analyzer |
| [Pitch to MIDI](https://github.com/hamelatoire-plugins/open-pitch-to-midi) | Guitar and bass to MIDI |
| [Open Stereo Scope](https://github.com/hamelatoire-plugins/open-stereo-scope) | Stereo scope and correlation meter |
| [Open Stereo Expander](https://github.com/hamelatoire-plugins/open-stereo-expander) | Mono-compatible stereo expander |
| [Open Auto Pitch](https://github.com/hamelatoire-plugins/open-auto-pitch) | Automatic pitch correction for voices |
| [Open Key Detector](https://github.com/hamelatoire-plugins/open-key-detector) | Key and scale detector |
| [Open Pitch Shifter](https://github.com/hamelatoire-plugins/open-pitch-shifter) | Pitch shifter playable from MIDI |
| [Open Utility](https://github.com/hamelatoire-plugins/open-utility) | Gain, pan, width, phase and mono tools |
| [Open Parametric EQ](https://github.com/hamelatoire-plugins/open-parametric-eq) | Eight-band parametric EQ |
| [Open Compressor](https://github.com/hamelatoire-plugins/open-compressor) | Compressor with sidechain and parallel mix |
| [Open Limiter](https://github.com/hamelatoire-plugins/open-limiter) | Brickwall limiter with true-peak detection |
| [Open Gate](https://github.com/hamelatoire-plugins/open-gate) | Noise gate and downward expander |
| [Open De-Esser](https://github.com/hamelatoire-plugins/open-de-esser) | Split-band and wideband de-esser |
| [Open IR Loader](https://github.com/hamelatoire-plugins/open-ir-loader) | Impulse response loader for cabinets and reverbs |
| [Open Step Sequencer](https://github.com/hamelatoire-plugins/open-step-sequencer) | MIDI step sequencer synced to the host |
| [Open Transient Shaper](https://github.com/hamelatoire-plugins/open-transient-shaper) | Level-independent transient shaper |
| [Open Saturator](https://github.com/hamelatoire-plugins/open-saturator) | Saturation and distortion with oversampling |
| [Open Bitcrusher](https://github.com/hamelatoire-plugins/open-bitcrusher) | Bit depth and sample rate reduction |
| [Open Lo-fi](https://github.com/hamelatoire-plugins/open-lofi) | Tape wobble, vinyl noise and bit reduction in one lo-fi effect |
| [Open Channel Strip](https://github.com/hamelatoire-plugins/open-channel-strip) | Console channel strip with selectable sound colours |
| [Open Auto Filter](https://github.com/hamelatoire-plugins/open-auto-filter) | Resonant filter swept by LFO and envelope |
| [Open Multiband Compressor](https://github.com/hamelatoire-plugins/open-multiband-compressor) | Three-band compressor with phase-coherent crossovers |
| [Open Chorus](https://github.com/hamelatoire-plugins/open-chorus) | Stereo multi-voice chorus with tempo sync |
| [Open Flanger](https://github.com/hamelatoire-plugins/open-flanger) | Stereo flanger with through-zero mode |
| [Open Phaser](https://github.com/hamelatoire-plugins/open-phaser) | Stereo phaser with 2 to 12 stages |
| [Open Tremolo](https://github.com/hamelatoire-plugins/open-tremolo) | Tremolo and auto-pan |
| [Open Vibrato](https://github.com/hamelatoire-plugins/open-vibrato) | Vibrato with depth in cents and tempo sync |
| [Open Ring Modulator](https://github.com/hamelatoire-plugins/open-ring-modulator) | Ring modulator and frequency shifter |
| [Open Delay](https://github.com/hamelatoire-plugins/open-delay) | Stereo, ping-pong and tape-style delay |
| [Open Reverb](https://github.com/hamelatoire-plugins/open-reverb) | Algorithmic reverb with 29 modes and freeze |
| [Open NAM Player](https://github.com/hamelatoire-plugins/open-nam-player) | Neural Amp Modeler player with cabinet IR loader |
| [Open Pad Sampler](https://github.com/hamelatoire-plugins/open-pad-sampler) | 16-pad sampler instrument |
| [Open Bass Pedalboard](https://github.com/hamelatoire-plugins/open-bass-pedalboard) | Bass pedalboard: any seven of seventeen bass effects, from compressor and amp drive to tuner, synth and reverb, in any order |
| [Open Wave Editor](https://github.com/hamelatoire-plugins/open-wave-editor) | Wave editor and recorder with waveform and spectrogram views |
| [Open SoundFont Player](https://github.com/hamelatoire-plugins/open-plugins/tree/main/plugins/open-soundfont-player) | SoundFont 2 bank player with reverb and chorus |
| [Open Convolution Reverb](https://github.com/hamelatoire-plugins/open-plugins/tree/main/plugins/open-convolution-reverb) | Convolution reverb with built-in rooms, halls and plates |
| [Open Level Rider](https://github.com/hamelatoire-plugins/open-plugins/tree/main/plugins/open-level-rider) | Level rider for voice, bass and solos |
| [Open Oscilloscope](https://github.com/hamelatoire-plugins/open-plugins/tree/main/plugins/open-oscilloscope) | Oscilloscope held still by pitch, level or tempo |

Every released plugin is in the bundle, from its first release on. Each release's notes list the exact plugin versions inside.

## Installing

### Windows

Download `open-plugins-bundle-<version>-windows-setup.exe` from the [latest release](https://github.com/hamelatoire-plugins/open-plugins/releases/latest) and run it. The plugins go to `C:\Program Files\Common Files\VST3` and `...\CLAP`. The installer isn't signed yet, so Windows SmartScreen may warn about it: choose **More info**, then **Run anyway**.

### macOS

Download `open-plugins-bundle-<version>-macos.pkg` from the [latest release](https://github.com/hamelatoire-plugins/open-plugins/releases/latest) and open it. Choose **Customize** to untick plugins or formats. The plugins (universal: Apple Silicon and Intel) go to `/Library/Audio/Plug-Ins/VST3`, `.../CLAP` and `.../Components` (Audio Units), so the installer asks for an administrator password.

The package isn't signed or notarized yet, so macOS refuses to open it at first ("can't be opened because Apple cannot check it for malicious software"):

- **macOS 15 Sequoia and later:** click **Done**, open **System Settings → Privacy & Security**, scroll down to the message about `open-plugins-bundle-…-macos.pkg` and click **Open Anyway**, then confirm with your password.
- **macOS 14 and earlier:** Control-click (or right-click) the pkg in Finder, choose **Open**, then **Open** again in the dialog.

Only the downloaded pkg is quarantined. The plugins it installs aren't, so hosts load them without the `xattr -dr com.apple.quarantine` step the plugins' own zips need. If you copied a plugin to `~/Library/Audio/Plug-Ins` before, delete that copy so your host doesn't list it twice. Logic and GarageBand may need a restart to find new Audio Units.

macOS has no uninstaller for packages. To remove a plugin, delete its bundles from the three folders above, then forget its receipts, for example:

```sh
pkgutil --pkgs | grep com.hamelatoire.bundle     # what the bundle installed
sudo pkgutil --forget com.hamelatoire.bundle.open-guitar-tuner.vst3
```

### Linux

Download the package for your distribution from the [latest release](https://github.com/hamelatoire-plugins/open-plugins/releases/latest) and install it as root. The plugins go to `/usr/lib/vst3` and `/usr/lib/clap`, where hosts look by default, so rescan plugins in your host afterwards.

```sh
sudo apt install ./open-plugins-bundle-<version>-linux-amd64.deb        # Debian and Ubuntu
sudo dnf install ./open-plugins-bundle-<version>-linux-x86_64.rpm       # Fedora
sudo pacman -U open-plugins-bundle-<version>-linux-x86_64.pkg.tar.zst   # Arch
```

To remove it, use `apt remove`, `dnf remove` or `pacman -R` with the package name `open-plugins-bundle`. The bundle's files overlap with the single-plugin packages, so install one or the other: the package manager refuses to overwrite a file that belongs to another package. Without root, copy the `.vst3` and `.clap` folders from the plugins' own zips into `~/.vst3` and `~/.clap`.

## How it's built

The bundle doesn't build plugins from source. CI downloads each plugin's `*-plugins-windows.zip` release asset and packs them with [Inno Setup](https://jrsoftware.org/isinfo.php), and each `*-plugins-macos-universal.zip` and packs them with `pkgbuild` and `productbuild` on a macOS runner, which also installs the result to check where every file lands. The Linux packages (`.deb`, `.rpm` and Arch) come from each plugin's `*-plugins-linux.zip` with `dpkg-deb`, `rpmbuild` and `makepkg`. Once a day it checks the plugins' latest releases and publishes a new bundle, with every installer, if any changed. See `docs/adr/` for the reasoning.

### Building

On Windows with PowerShell 7, Python 3 and [Inno Setup 6](https://jrsoftware.org/isdl.php) (`choco install innosetup`):

```powershell
./installer/windows/build.ps1 -Version 0.1.0
```

The installer lands in `build/installer/`.

On a Mac with Python 3 and `jq` (built into macOS 15, otherwise `brew install jq`):

```sh
./installer/macos/build.sh --version 0.1.0
```

The package lands in `build/macos/installer/`. `--releases releases.json` takes a file from `installer/find_releases.py`, so several builds hold the same releases, as in CI, and `--skip-installer` only downloads and writes `build/macos/distribution.xml` (that part also runs on Linux).

### Signing the macOS package

Signing and notarization are off until these repository secrets exist; then CI does both on every build:

| Secret | What it holds |
|---|---|
| `MACOS_APP_CERT_P12` | the "Developer ID Application" certificate and key, as base64 of a `.p12`, to sign the plugin bundles |
| `MACOS_INSTALLER_CERT_P12` | the "Developer ID Installer" certificate and key, as base64 of a `.p12`, to sign the pkg |
| `MACOS_CERT_PASSWORD` | the password of both `.p12` files |
| `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` | an Apple ID, its team ID and an app-specific password, for `notarytool` |

Notarization runs only when both certificates are there, since Apple rejects a pkg whose plugins aren't signed with a Developer ID. Locally, `build.sh` signs when `MACOS_APP_IDENTITY` and `MACOS_INSTALLER_IDENTITY` name identities in your keychain.

## The plugin family's rules

This repository also records the rules every plugin in the family follows: the shared stack and layout ([ADR 0006](docs/adr/0006-plugin-family-rules.md)), the release assets the bundle relies on ([ADR 0007](docs/adr/0007-release-assets-are-a-contract.md) for Windows, [ADR 0009](docs/adr/0009-macos-installer.md) for macOS and [ADR 0010](docs/adr/0010-linux-packages.md) for Linux), and the registry of plugin IDs and installer AppIds ([ADR 0008](docs/adr/0008-identity-registry.md)).

## Licence

GPL-3.0-or-later, like the plugins. See `COPYING`.
