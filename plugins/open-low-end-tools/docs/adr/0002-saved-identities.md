---
status: proposed
---

# Saved identities

What hosts and preset files save. The owner approves these before the first release, and they never change after it (the root's ADR 0010).

| What | Value |
|---|---|
| CLAP ID | `com.hamelatoire.low-end-tools` |
| VST3 class ID | `HamelatoireLowEn` |
| Bundle name | `OpenLowEndTools` |
| Plugin name, which names the preset folder | `Open Low-End Tools` |
| Persist key | `user-preset` |

| Parameter `#[id]` | Name | Range | Default |
|---|---|---|---|
| `rumble-on` | Rumble Filter | off, on | off |
| `rumble-freq` | Rumble Cutoff | 15 to 40 Hz, skewed by -1 | 20 Hz |
| `rumble-slope` | Rumble Slope | `12`, `24` (dB per octave) | `12` |
| `sub-on` | Sub | off, on | off |
| `sub-level` | Sub Level | -24 to +12 dB | -6 dB |
| `harmonics-on` | Harmonics | off, on | off |
| `harmonics-level` | Harmonics Level | -24 to +12 dB | 0 dB |
| `mono-on` | Mono Low End | off, on | off |
| `mono-freq` | Mono Below | 40 to 300 Hz, skewed by -1 | 120 Hz |

The ranges are saved too: a VST3 host keeps a parameter as a fraction of its range.

## Not chosen yet

The Audio Unit's codes, the installer's `AppId` and the package names. They come with a `packaging.toml`, before the first release (the root's ADR 0015).

## Consequences

- `packaging/identities.json` holds the two plugin IDs, and `scripts/identities.py` checks that no other plugin has them.
- A later choice, such as a sub two octaves down, gets a new parameter beside these.
