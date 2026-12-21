---
status: accepted (built)
---

# Releasing one plugin from a repository with many

Open Bass Pedalboard ADR 0006, the same in every plugin: a merged pull request with `release:patch`, `release:minor` or `release:major` publishes a release, bumping the newest `v*` tag. Here a tag has to say which plugin it is, and a label which plugins it releases.

- **Tags here are `<repo>/vX.Y.Z`** (`open-chorus/v1.4.0`). The plugin's next version comes from its newest tag under that prefix. Its release in its own repository is tagged `vX.Y.Z` as before ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)).
- **The labels stay the same three.** A merged pull request with one releases **every plugin whose directory it changed**, each bumped by that level. A pull request that only changes a shared crate releases nothing unless it also carries `release:all-affected`, which releases every plugin that uses the crate.
- **Pushing a tag** such as `open-chorus/v1.5.0` releases that plugin at that version, as pushing `v1.5.0` does today.
- CI stamps each released plugin's `plugins/<repo>/Cargo.toml` with its own version before building (`scripts/set_version.py`).
- `scripts/release_plan.py` turns the labels, the changed files or the tag into the list of releases, and `build.yml` runs one release job per plugin.

## Considered Options

- **A label per plugin and level** (`release:open-chorus:minor`): exact, but 210 labels, and a new plugin needs three more.
- **Release every plugin a shared crate change touches, always:** a fix to `presets` would publish 25 releases at once and 25 update notices for a change most users won't hear.
- **One version for the whole family:** simpler tags, but a plugin that hasn't changed would announce a new version.

## Consequences

- To release one plugin, keep the pull request to that plugin's directory. A pull request that changes two plugins and carries a label releases both.
- A shared-crate fix that matters for sound or stability is released on purpose, with `release:all-affected`, or later with each plugin's next release.
- Pushes to `main` still run one at a time, so two releases of one plugin can't take the same version.
- The bundle sees each plugin's new release in its repository, as today, and releases itself the next day (Open Plugins Bundle ADR 0004).
