---
status: accepted (built)
---

# Saved identities

Hosts and sessions save these. They can change until the plugin's first release, and never after it (the root's ADR 0010).

| What | Identity |
| --- | --- |
| CLAP ID | `com.hamelatoire.metronome` |
| VST3 class ID | `HamelatoireMetro` |
| Audio Unit code | `aufx` `Metr` `Hmlt` |
| Audio Unit identifier | `com.hamelatoire.metronome` |
| Windows installer's `AppId` | `8C03A4C2-D3CE-410D-AD02-C9E8E72A96DD` |
| macOS packages | `com.hamelatoire.open-metronome.vst3`, `.clap`, `.au` |
| Linux package | `open-metronome` |
| Parameters | `on`, `follow`, `tempo`, `beats`, `subdivision`, `sub_level`, `sound`, `level`, `pan`, `output`, `beat_1` to `beat_16` |
| `follow` | `host`, `host-then-own`, `own` |
| `subdivision` | `1`, `2`, `3`, `4` |
| `sound` | `click`, `beep`, `wood`, `noise` |
| `output` | `mix`, `click` |
| `beat_1` to `beat_16` | `accent`, `normal`, `quiet`, `off` |

`the_saved_ids_stay_as_they_are` holds the CLAP and VST3 IDs and the parameters. The Audio Unit, installer and package identities are in `packaging.toml`. All but the parameters are also in `packaging/identities.json`, where `scripts/identities.py` checks that no other plugin has them.

## Consequences

- A new sound, subdivision or level goes at the end of its list, with an ID of its own.
