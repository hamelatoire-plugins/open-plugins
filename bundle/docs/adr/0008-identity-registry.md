---
status: accepted
---

# One registry of the family's saved identities

Hosts and Windows save identities, and two plugins that share one collide: a host loads the wrong plugin, or one installer upgrades or uninstalls another. This table is the one place to check that a new identity is free. Add a row when a plugin is created; never change a row.

| Repository | CLAP ID | VST3 class ID | AU subtype (manufacturer `Hmlt`) | Installer AppId |
|---|---|---|---|---|
| open-guitar-tuner | `com.hamelatoire.tuner` | `HamelatoireTuner` | `Tunr` | `652CDB2E-79BC-48ED-94C8-6E769144B21C` |
| open-loudness-meter | `com.hamelatoire.loudness` | `HamelatoireLoudn` | `Ldns` | `462AFF7A-1AE6-4BEE-8569-E08F7353D5D1` |
| open-spectrum-analyzer | `com.hamelatoire.spectrum-analyzer` | `HamelatoireSpctr` | `Spct` | `591BD9C8-2E46-484E-BD1F-F9A9774A8235` |
| open-pitch-to-midi | `com.hamelatoire.pitch-to-midi` | `HamelatoireP2Mid` | none yet | `BA953A9D-C33B-470F-A540-13169C241C5B` |
| open-stereo-scope | `com.hamelatoire.stereo-scope` | `HamelatoireStrSc` | `Ster` | `84654C08-FCCA-4CEE-BD02-96CB980CA77F` |
| open-stereo-expander | `com.hamelatoire.stereo-expander` | `HamelatoireStrEx` | `Sexp` | `E2F0D637-CA4E-498E-9C5C-A74957577AF6` |
| open-auto-pitch | `com.hamelatoire.auto-pitch` | `HamelatoireAPtch` | `Atpt` | `791E802D-8F52-414F-A534-15459959C518` |
| open-key-detector | `com.hamelatoire.key-detector` | `HamelatoireKeyDt` | `Keyd` | `5B0A7C0B-0DE7-43D2-A2E2-5F8B8603D5CC` |
| open-pitch-shifter | `com.hamelatoire.pitch-shifter` | `HamelatoirePShft` | `Pshf` | `01EC98E8-2517-42EA-8AC2-1C640BB1EDE4` |
| open-plugins-bundle (this installer) | | | | `D8C729D1-8721-4CC0-9869-6D0FD86DD088` |

## Consequences

- A new plugin generates a fresh GUID for its `AppId` (`[guid]::NewGuid()` in PowerShell) and picks a CLAP ID, a 16-byte VST3 class ID starting with `Hamelatoire`, and a 4-character AU subtype that aren't in this table.
- The rows are copied from each repository's source. If they ever disagree, the plugin's repository wins, because that's what users have saved: fix the table.
