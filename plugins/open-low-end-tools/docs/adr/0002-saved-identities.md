---
status: proposed
---

# Saved identities

What hosts and preset files save. The owner approves these before the first release, and they never change after it (the root's ADR 0010).

| What | Value |
|---|---|
| CLAP ID | `com.hamelatoire.low-end-tools` |
| VST3 class ID | `HamelatoireLowEn` |
| Audio Unit code | `aufx` `Lend` `Hmlt` |
| Audio Unit identifier | `com.hamelatoire.low-end-tools` |
| Windows installer's `AppId` | `22CA66BC-66F1-4A53-AEC1-2B46616F0E39` |
| macOS packages | `com.hamelatoire.open-low-end-tools.vst3`, `.clap`, `.au` |
| Linux package | `open-low-end-tools` |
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
| `harmonics-from` | Harmonics From | `note`, `low-end` | `note` |
| `harmonics-below` | Harmonics Below | 40 to 300 Hz, skewed by -1 | 120 Hz |
| `harmonics-tone` | Harmonics Tone | 0 to 1 | 0.5 |
| `harmonics-low-cut` | Harmonics Low Cut | 20 to 400 Hz, skewed by -1 | 20 Hz, off |
| `harmonics-expand` | Harmonics Expander | 0 to 1 | 0 |
| `harmonics-invert` | Harmonics Invert | off, on | off |
| `low-end-level` | Low End Level | -48 (none) to 0 dB | 0 dB |
| `low-end-limit` | Low End Limit | -24 to 0 dB | 0 dB |
| `final-low-cut` | Final Low Cut | 20 to 200 Hz, skewed by -1 | 20 Hz, off |
| `mono-on` | Mono Low End | off, on | off |
| `mono-freq` | Mono Below | 40 to 300 Hz, skewed by -1 | 120 Hz |

The ranges are saved too: a VST3 host keeps a parameter as a fraction of its range.

## Consequences

- `packaging/identities.json` holds the plugin IDs and the packaging identities, which come from `packaging.toml` (the root's ADR 0015), and `scripts/identities.py` checks that no other plugin has them.
- A later choice, such as a sub two octaves down, gets a new parameter beside these.
