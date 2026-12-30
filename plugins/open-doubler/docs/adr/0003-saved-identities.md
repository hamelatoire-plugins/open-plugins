---
status: accepted (built)
---

# The saved identities

Hosts and installers save these, so from the first release none may change ([the root's ADR 0010](../../../../docs/adr/0010-saved-identities-and-the-registry.md)). Until then they can. `saved_identities_are_the_ones_the_adr_lists` holds the ones in the source, and `packaging/identities.json` lists the packages' too.

| What | Value |
| --- | --- |
| CLAP ID | `com.hamelatoire.doubler` |
| VST3 class ID | `HamelatoireDoubl` |
| Name, which names the preset folder too | `Open Doubler` |
| Each voice's parameters, for `v1` to `v4` | `v1_on`, `v1_delay`, `v1_detune`, `v1_level`, `v1_pan` |
| The shared parameters | `timing_drift`, `pitch_drift`, `low_cut`, `high_cut`, `dry`, `voices` |
| Persist key | `user-preset` |
| Audio Unit | `aufx` `Dblr` `Hmlt`, `com.hamelatoire.doubler` |

A knob's range is saved too, in effect: hosts keep a parameter as a fraction of it.
