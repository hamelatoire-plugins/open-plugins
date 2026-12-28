---
status: accepted (built)
---

# Releasing one plugin from a repository with many

Open Bass Pedalboard ADR 0006, the same in every plugin: a merged pull request with `release:patch`, `release:minor` or `release:major` publishes a release, bumping the newest `v*` tag. Here a tag has to say which plugin it is, and a label which plugins it releases.

- **Tags here are `<repo>/vX.Y.Z`** (`open-chorus/v1.4.0`). The plugin's next version comes from its newest tag under that prefix. Its release in its own repository is tagged `vX.Y.Z` as before ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)).
- **The labels stay the same three.** A merged pull request with one releases **every plugin whose directory it changed**, each bumped by that level. A pull request that only changes a shared crate releases nothing unless it also carries `release:all-affected`, which releases every plugin that uses the crate.
- **`release:all-affected` ignores dev-dependencies.** A crate that a plugin, or a shared crate it uses, needs only in its tests is not in what users install, so a change to `crates/conformance` ([ADR 0014](0014-one-conformance-test-for-every-plugin.md)) releases nothing. That holds for the crate's entries in `Cargo.lock` too. Normal and build dependencies count, directly and through other shared crates. CI still tests every plugin that uses the crate ([ADR 0009](0009-ci-builds-only-what-a-change-affects.md)).
- **`release:all-affected` never makes a first release.** A plugin with no release yet is left out, because its first release makes its identities permanent ([ADR 0010](0010-saved-identities-and-the-registry.md)). Its first release comes from a pull request that changes its own directory, or from a pushed tag.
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
- Pushes to `main` still run one at a time, so two releases of one plugin can't take the same version. They wait in a queue of up to 100 (`queue: max`), because GitHub's default cancels a waiting run when a newer one arrives, and its release with it.
- **A release can be rerun.** Each release's notes hold an invisible line with this repository and the full source commit, `<!-- built-from: … -->`, so don't remove it when editing them. `scripts/publish_release.py` skips publishing a complete release from the same commit and still tags it, and stops at the same version from any other commit. A short commit in the text wouldn't do: it can be ambiguous, and a commit's subject could contain it. Comparing the files wouldn't either, because a rebuild gives different bytes.
- **A plugin already tagged at a commit keeps that version** when the commit's run is repeated, or when a label and a pushed tag name the same commit; the pushed tag wins if it comes first. A plugin already released from a later commit is left out, since that release has the change.
- **A plugin with releases but no tags here stops the plan.** With no tag to bump from, the plan would start again at 0.1.0, below what users have. That happens when a moved plugin's old tags were never pushed (`scripts/move-plugin.sh` prints the command). A plugin that has never been released still starts at 0.1.0.
- **A version older than the release home's newest is refused,** such as a mistyped tag: installed copies would never be told of it.
- **A failed lookup stops the run.** Only an empty answer means no pull request, or no earlier release.
- The bundle sees each plugin's new release in its repository, as today, and releases itself the next day (Open Plugins Bundle ADR 0004).
