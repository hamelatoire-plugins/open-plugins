---
status: accepted (built)
---

# A release label on the pull request publishes a release

**In open-plugins,** where the bundle now lives, a label releases the bundle when the pull request changed the bundle's own files (on any other, the label is the plugin's), tags are `open-plugins-bundle/vX.Y.Z`, and pushing a tag releases nothing: run `bundle.yml` by hand or use a label (open-plugins ADR 0011). A merge that isn't only documentation and releases nothing builds the bundle, so its installers can be downloaded from that run. The owner asked for that on 29 December 2026.

As in the plugin repositories, a merged pull request publishes a release when it carries `release:patch`, `release:minor` or `release:major`, which bumps that part of the newest `v*` tag. The first release is `v0.1.0`. Pushing a tag such as `v0.2.0` releases that version as is. Use a label when the installer itself changes (a new plugin in `plugins.json`, a fix to `bundle.iss`).

## Consequences

- A merge without a label publishes nothing, and builds nothing: the pull request already did, unless it changed only docs or the bots. The daily run ([ADR 0004](0004-daily-release-when-a-plugin-changes.md)) still picks up new plugin releases.
- Runs on `main` go one at a time, so two releases can't take the same version.
