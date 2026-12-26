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
| open-utility | `com.hamelatoire.utility` | `HamelatoireUtily` | `Util` | `EDAA980F-E90D-4CE9-8B77-E3F16906A2DE` |
| open-parametric-eq | `com.hamelatoire.parametric-eq` | `HamelatoirePeqz_` | `Peqz` | `49F2A7D5-5860-4748-AD30-08DAD090F990` |
| open-compressor | `com.hamelatoire.compressor` | `HamelatoireCompr` | `Comp` | `8076EACB-EFD1-4EF3-BAAD-841F600B25B1` |
| open-limiter | `com.hamelatoire.limiter` | `HamelatoireLimtr` | `Limt` | `E3AA8F5D-B56E-4928-917F-B1F88C9EBEBD` |
| open-gate | `com.hamelatoire.gate` | `HamelatoireGate1` | `Gate` | `5C49D8A9-6694-4F11-8BC0-FEAF25B46135` |
| open-de-esser | `com.hamelatoire.de-esser` | `HamelatoireDeEss` | `Dess` | `14ED5F2B-80B3-4E92-9DF2-04EBFA8EE335` |
| open-ir-loader | `com.hamelatoire.ir-loader` | `HamelatoireIRLdr` | `Irld` | `35B982B3-EA41-4DCD-B992-ADCA5BCB26C0` |
| open-step-sequencer | `com.hamelatoire.step-sequencer` | `HamelatoireStSeq` | `Sseq` | `384CE045-32A8-446A-80AE-A042A3AFCC07` |
| open-transient-shaper | `com.hamelatoire.transient-shaper` | `HamelatoireTrns1` | `Trns` | `12DB94C0-DC66-4E2D-8801-048EF78FB1C0` |
| open-saturator | `com.hamelatoire.saturator` | `HamelatoireSatr_` | `Satr` | `AF327257-83FF-4C07-9E25-2BB4167ADF2F` |
| open-bitcrusher | `com.hamelatoire.bitcrusher` | `HamelatoireBcrs_` | `Bcrs` | `D55F68F2-CBD7-4ACD-86E1-54A2DE91186E` |
| open-channel-strip | `com.hamelatoire.channel-strip` | `HamelatoireChst_` | `Chst` | `DA7B8200-98F3-42D7-AAEA-B1351CB84EC7` |
| open-auto-filter | `com.hamelatoire.auto-filter` | `HamelatoireAflt_` | `Aflt` | `9DFA8E39-B7E1-4D10-A94C-4C536FCF99B7` |
| open-multiband-compressor | `com.hamelatoire.multiband-compressor` | `HamelatoireMbcmp` | `Mbcp` | `338FE402-D344-4B77-9F85-A4D5074068CE` |
| open-nam-player | `com.hamelatoire.nam-player` | `HamelatoireNAMPl` | `Namp` | `B5D6CAAE-6770-4588-8BEC-F5390C482052` |
| open-chorus | `com.hamelatoire.chorus` | `HamelatoireChrs_` | `Chrs` | `B2CB2D6F-F8FA-4835-A46E-FA7DA7BDF14B` |
| open-flanger | `com.hamelatoire.flanger` | `HamelatoireFlngr` | `Flng` | `30308536-FA3C-4442-8AE2-1264336CB7FC` |
| open-phaser | `com.hamelatoire.phaser` | `HamelatoirePhsr_` | `Phsr` | `25BBD543-D5DC-4ECC-BC68-178077E274E1` |
| open-tremolo | `com.hamelatoire.tremolo` | `HamelatoireTrem_` | `Trem` | `91437320-1AB2-4FC6-8AB2-4B8D204B638D` |
| open-ring-modulator | `com.hamelatoire.ring-modulator` | `HamelatoireRmfs_` | `Rmfs` | `74ECB29D-A9A9-4623-9D92-1D4564B8A8DC` |
| open-delay | `com.hamelatoire.delay` | `HamelatoireDlay_` | `Dlay` | `DB5FE286-6CFD-437E-8E66-A85870F6AC86` |
| open-reverb | `com.hamelatoire.reverb` | `HamelatoireRvrb_` | `Rvrb` | `F7A0228E-D05E-4B8B-BC35-BF11469EF4E7` |
| open-lofi | `com.hamelatoire.lofi` | `HamelatoireLofi_` | `Lofi` | `28F3A03D-D012-4DC9-89D8-0850EABC454B` |
| open-vibrato | `com.hamelatoire.vibrato` | `HamelatoireVibr_` | `Vibr` | `D13566D9-CCDC-4060-9D85-E19603E6B2DE` |
| open-pad-sampler | `com.hamelatoire.pad-sampler` | `HamelatoirePads_` | `Pads` | `CDBEE942-32F0-4B29-A3AE-859CCF364EBB` |
| open-bass-pedalboard | `com.hamelatoire.bass-pedalboard` | `HamelatoireBpdl_` | `Bpdl` | `259F39B7-13A9-4069-A48B-9301DF201E7A` |
| open-wave-editor | `com.hamelatoire.wave-editor` | `HamelatoireWved_` | `Wved` | `194877E2-C6D7-4142-9A06-48E1587E0E64` |
| open-plugins-bundle (this installer) | | | | `D8C729D1-8721-4CC0-9869-6D0FD86DD088` |

## Consequences

- A new plugin generates a fresh GUID for its `AppId` (`[guid]::NewGuid()` in PowerShell) and picks a CLAP ID, a 16-byte VST3 class ID starting with `Hamelatoire`, and a 4-character AU subtype that aren't in this table.
- The macOS installer's package identifiers, `com.hamelatoire.bundle.<repo>.<vst3|clap|au>`, are saved identities too: macOS keeps receipts under them. They follow from the repository name, so a new plugin needs no new entry here ([ADR 0009](0009-macos-installer.md)).
- The rows are copied from each repository's source. If they ever disagree, the plugin's repository wins, because that's what users have saved: fix the table.
