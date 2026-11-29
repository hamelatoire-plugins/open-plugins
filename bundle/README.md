# Open Plugins Bundle

One Windows installer for every free, GPL plugin from [hamelatoire-plugins](https://github.com/hamelatoire-plugins): tick the plugins and formats (VST3, CLAP) you want, and it installs them where every host looks.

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

A plugin joins the bundle with its first release. Each release's notes list the exact plugin versions inside.

## Installing

Download `open-plugins-bundle-<version>-windows-setup.exe` from the [latest release](https://github.com/hamelatoire-plugins/open-plugins-bundle/releases/latest) and run it. The plugins go to `C:\Program Files\Common Files\VST3` and `...\CLAP`. The installer isn't signed yet, so Windows SmartScreen may warn about it: choose **More info**, then **Run anyway**.

On macOS and Linux, download each plugin from its own release page.

## How it's built

The bundle doesn't build plugins from source. CI downloads each plugin's `*-plugins-windows.zip` release asset and packs them with [Inno Setup](https://jrsoftware.org/isinfo.php). Once a day it checks the plugins' latest releases and publishes a new bundle if any changed. See `docs/adr/` for the reasoning.

### Building

On Windows with PowerShell 7 and [Inno Setup 6](https://jrsoftware.org/isdl.php) (`choco install innosetup`):

```powershell
$env:GH_TOKEN = gh auth token   # optional, avoids GitHub's rate limit
./installer/windows/build.ps1 -Version 0.1.0
```

The installer lands in `build/installer/`.

## The plugin family's rules

This repository also records the rules every plugin in the family follows: the shared stack and layout ([ADR 0006](docs/adr/0006-plugin-family-rules.md)), the release assets the bundle relies on ([ADR 0007](docs/adr/0007-release-assets-are-a-contract.md)), and the registry of plugin IDs and installer AppIds ([ADR 0008](docs/adr/0008-identity-registry.md)).

## Licence

GPL-3.0-or-later, like the plugins. See `COPYING`.
