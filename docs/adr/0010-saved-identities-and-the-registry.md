---
status: accepted (built)
---

# Saved identities don't move, and the workspace checks them

Moving a plugin's source changes nothing a host, an OS or an installer saved: its `CLAP_ID`, `VST3_CLASS_ID`, AU manufacturer and subtype, parameter and persist IDs, preset keys, installer `AppId`, macOS package identifiers and Linux package names all stay as they are, in the plugin's own source. Each plugin's rules about them stay in its `AGENTS.md` and ADRs.

What changes is that every plugin's source is now in one place, so the identity registry can be checked. It is `packaging/identities.json`: each plugin's CLAP ID, VST3 class ID and packaging identities (AU codes, AU bundle identifiers, `AppId`, package names). `scripts/identities.py` reads the same values from each plugin's source, and the test `test_identities_are_unique` runs it. It fails if two plugins share one, if a plugin has no entry or one that disagrees with its source, or if a released plugin's entry changed ([ADR 0015](0015-one-set-of-packaging-scripts.md)).

**If the registry and a released plugin's source disagree, find what users have,** in its published release, and put the other one right. Never change an identity users have.

The registry was a hand-kept table in Open Plugins Bundle ADR 0008, with 36 plugins and the bundle. It moved here on 27 December 2026, before the bundle itself ([ADR 0011](0011-website-addresses-stay-and-the-bundle-moves-in.md)). All 36 rows matched the plugins' sources.

**The bundle has an entry too,** its `AppId` and Linux package name, so no plugin can take them. Its source isn't here yet, so nothing compares the entry with it; both were read from the bundle's source at `v0.3.12`. Its macOS package identifiers, `com.hamelatoire.bundle.<repo>.<format>`, follow from the plugins' repository names and aren't listed.

## Consequences

- A new plugin gets fresh identities and its entry in the same pull request ([Creating a plugin](../new-plugin.md)), and the test checks both.
- Parameter, enum variant, persist and preset IDs aren't in the registry: they only have to be unique within a plugin, and each plugin's own tests hold them.
