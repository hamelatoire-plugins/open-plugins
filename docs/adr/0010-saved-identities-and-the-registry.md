---
status: proposed
---

# Saved identities don't move, and the workspace checks them

Moving a plugin's source changes nothing a host, an OS or an installer saved: its `CLAP_ID`, `VST3_CLASS_ID`, AU manufacturer and subtype, parameter and persist IDs, preset keys, installer `AppId`, macOS package identifiers and Linux package names all stay as they are, in the plugin's own source. Each plugin's rules about them stay in its `AGENTS.md` and ADRs.

What changes is that every plugin's source is now in one place, so the identity registry (Open Plugins Bundle ADR 0008), a hand-kept table, can be checked. A test here, `identities_are_unique`, reads each plugin's CLAP ID, VST3 class ID, AU codes, AU bundle identifiers and `AppId` from its source and fails if two plugins share one, or if a plugin's row in the registry disagrees with its source.

The identities in the Audio Unit, installer and Linux package scripts are also recorded in `packaging/identities.json`, and the test fails if one differs from the record ([ADR 0015](0015-one-set-of-packaging-scripts.md)).

The bundle moves in, and the registry with it ([ADR 0011](0011-website-addresses-stay-and-the-bundle-moves-in.md)).

## Consequences

- A new plugin created here gets fresh identities and a row in the registry in the same pull request, and the test checks both.
- Plugins that haven't moved yet aren't checked by the test. The registry stays the source for those.
