---
status: accepted (built)
---

# Saved identities

Hosts and sessions save these. They can change until the plugin's first release, and never after it (the root's ADR 0010).

| What | Identity |
| --- | --- |
| CLAP ID | `com.hamelatoire.metronome` |
| VST3 class ID | `HamelatoireMetro` |
| Parameters | `on`, `follow`, `tempo`, `beats`, `subdivision`, `sub_level`, `sound`, `level`, `pan`, `output`, `beat_1` to `beat_16` |
| `follow` | `host`, `host-then-own`, `own` |
| `subdivision` | `1`, `2`, `3`, `4` |
| `sound` | `click`, `beep`, `wood`, `noise` |
| `output` | `mix`, `click` |
| `beat_1` to `beat_16` | `accent`, `normal`, `quiet`, `off` |

`the_saved_ids_stay_as_they_are` holds the whole table. The CLAP and VST3 IDs are also in `packaging/identities.json`, where `scripts/identities.py` checks that no other plugin has them.

## Consequences

- A new sound, subdivision or level goes at the end of its list, with an ID of its own.
- The Audio Unit codes, the installer's `AppId` and the package names are chosen with `packaging.toml`, before the first release.
