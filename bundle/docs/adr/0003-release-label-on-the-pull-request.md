---
status: accepted (built)
---

# A release label on the pull request publishes a release

**In open-plugins,** where the bundle now lives, a label releases the bundle when the pull request changed the bundle's own files (on any other, the label is the plugin's), tags are `open-plugins-bundle/vX.Y.Z`, and pushing a tag releases nothing: run `bundle.yml` by hand or use a label (open-plugins ADR 0011). A merge that changes the bundle's own files and has no label builds the bundle and releases nothing, so its installers can be downloaded from that run. Their names start with `unreleased-` and the commit, and they have the newest bundle's version, so the next release updates them. Any other merge builds no bundle. From 29 to 30 December 2026 every merge that wasn't only documentation did, but the bundle holds released plugins, not merged code: of 31 such merges, one had changed the bundle's own files.

As in the plugin repositories, a merged pull request publishes a release when it carries `release:patch`, `release:minor` or `release:major`, which bumps that part of the newest `v*` tag. The first release is `v0.1.0`. Pushing a tag such as `v0.2.0` releases that version as is. Use a label when the installer itself changes (a new plugin in `plugins.json`, a fix to `bundle.iss`).

## Consequences

- A merge without a label publishes nothing. In open-plugins it still builds the bundle if it changed the bundle's own files. The daily run ([ADR 0004](0004-daily-release-when-a-plugin-changes.md)) still picks up new plugin releases.
- Runs on `main` go one at a time, so two releases can't take the same version.
