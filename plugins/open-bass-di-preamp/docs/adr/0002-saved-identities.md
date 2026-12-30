---
status: accepted (built)
---

# The saved identities

Hosts save these in projects, so from the first release none may change ([the root's ADR 0010](../../../../docs/adr/0010-saved-identities-and-the-registry.md)). Until then they can. `saved_identities_are_the_ones_the_adr_lists` holds them, but for the packaging ones, which `scripts/identities.py` at the root does.

| What | Value |
| --- | --- |
| CLAP ID | `com.hamelatoire.bass-di-preamp` |
| VST3 class ID | `HamelatoireBDiP_` |
| Audio Unit code | `aufx` `Bsdi` `Hmlt` |
| Audio Unit identifier | `com.hamelatoire.bass-di-preamp` |
| Windows installer's `AppId` | `A4366094-EF22-4350-826F-A544D9197EB0` |
| macOS packages | `com.hamelatoire.open-bass-di-preamp.vst3`, `.clap`, `.au` |
| Linux package | `open-bass-di-preamp` |
| Name, which is also the user presets' folder | `Open Bass DI Preamp` |
| Parameters | `bypass`, `drive`, `voicing`, `low_cut`, `grunt`, `mid`, `mid_freq`, `attack`, `presence`, `blend`, `level` |
| `voicing` | `tight`, `valve`, in that order |
| `low_cut` | `off`, `90`, `120`, `160`, in that order |
| Persisted field | `user-preset` |

A knob's range is saved too, in effect: hosts keep a parameter as a fraction of it.

The Audio Unit, installer and package identities are in `packaging.toml` ([the root's ADR 0015](../../../../docs/adr/0015-one-set-of-packaging-scripts.md)).

The parameter IDs follow the pedal's, but for `voicing` in place of its `valve` switch and `mid_freq` in place of `mid_high`.
