---
status: accepted (built)
---

# The saved identities

Hosts and installers save these, so from the first release none may change ([the root's ADR 0010](../../../../docs/adr/0010-saved-identities-and-the-registry.md)). Until then they can. `saved_identities_are_the_ones_the_adr_lists` holds the ones in the source, and `packaging/identities.json` lists the packages' too.

| What | Value |
| --- | --- |
| CLAP ID | `com.hamelatoire.level-rider` |
| VST3 class ID | `HamelatoireLvRdr` |
| Name | `Open Level Rider` |
| Parameters | `reference`, `target`, `distance`, `range`, `speed`, `hold_below` |
| `reference` | `level`, `mix`, in that order |
| Audio Unit | `aufx` `LvRd` `Hmlt`, `com.hamelatoire.level-rider` |

A knob's range is saved too, in effect: hosts keep a parameter as a fraction of it.
