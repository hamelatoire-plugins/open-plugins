---
status: accepted (built)
---

# The saved identities

Hosts save these in projects, so from the first release none may change ([the root's ADR 0010](../../../../docs/adr/0010-saved-identities-and-the-registry.md)). Until then they can. `saved_identities_are_the_ones_the_adr_lists` holds them.

| What | Value |
| --- | --- |
| CLAP ID | `com.hamelatoire.bass-di-preamp` |
| VST3 class ID | `HamelatoireBDiP_` |
| Name, which is also the user presets' folder | `Open Bass DI Preamp` |
| Parameters | `bypass`, `drive`, `voicing`, `low_cut`, `grunt`, `mid`, `mid_freq`, `attack`, `presence`, `blend`, `level` |
| `voicing` | `tight`, `valve`, in that order |
| `low_cut` | `off`, `90`, `120`, `160`, in that order |
| Persisted field | `user-preset` |

A knob's range is saved too, in effect: hosts keep a parameter as a fraction of it.

There is no `packaging.toml` yet. The Audio Unit's codes, the installer's `AppId` and the package names come with it, before the first release ([the root's ADR 0015](../../../../docs/adr/0015-one-set-of-packaging-scripts.md)).

The parameter IDs follow the pedal's, but for `voicing` in place of its `valve` switch and `mid_freq` in place of `mid_high`.
