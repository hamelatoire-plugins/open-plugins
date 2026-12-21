---
status: proposed
---

# One repository for every plugin in the family

The family has about 70 `open-*` repositories, each with the same stack, the same `build.yml`, the same release workflow and the same installers. That shape costs more each time a plugin is added:

- **The same change, 70 times.** A nice-plug bump, a fix to `build.yml`, a new runner or a new family rule (Open Plugins Bundle ADR 0006: "a rule changed for one plugin should change for all of them") is one pull request per repository.
- **Copied code with nothing keeping it in step.** 25 plugins carry the same `user_presets.rs`. The pedalboard carries `pitch.rs`, `analyzer.rs`, `crusher.rs`, `quantize.rs`, `filter.rs`, `cabinet.rs`, `convolver.rs`, `ir.rs`, `engine.rs`, `resample.rs` and `src/nam/` from four other plugins. The compressors share `dynamics/`, the modulation plugins `lfo.rs`, the IR plugins their convolver. The rule is "a fix goes there too", and nothing checks it.
- **Build minutes.** Each repository builds nice-plug, egui, wgpu and the rest from nothing, on three platforms, for every pull request.

This repository, `hamelatoire-plugins/open-plugins`, holds every plugin's source in one Cargo workspace ([ADR 0004](0004-a-cargo-workspace-of-plugins-and-shared-crates.md)), with the copied code as shared crates ([ADR 0005](0005-shared-crates-instead-of-copied-files.md)). The plugin repositories stay where users find them, as the home of each plugin's releases, website and update notice ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)).

## Considered Options

- **Keep separate repositories, and move the copied code into a shared-crates repository** pulled in as a git dependency: fixes the copied code, but not the 70 workflows, the 70 nice-plug pins or the cold builds. A fix to a shared crate would still need a pull request in every plugin to move its pin.
- **Keep separate repositories, and script the same change across them** (a bot that opens 70 pull requests): cheaper to start, but every change still waits on 70 runs, and the copied code stays copied.
- **Git submodules in a parent repository:** two places to commit every change, and a workspace that only builds if every submodule is on a matching commit.
- **The bundle repository as the monorepo:** Open Plugins Bundle ADR 0001 builds only from released plugins, on purpose, and its daily release and identities are its own. It can move in later ([ADR 0010](0010-saved-identities-and-the-registry.md)); it doesn't have to.

## Consequences

- One pull request can change a shared crate and every plugin that uses it, tested together.
- Releases have to say which plugin they are for ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)), and CI has to build only what a change affects, or it costs more minutes than today ([ADR 0009](0009-ci-builds-only-what-a-change-affects.md)).
- Plugins move in one at a time, with their history ([ADR 0006](0006-moving-a-plugin-in-with-its-history.md)). Until a plugin moves, its repository works as it does today.
- The family rules in Open Plugins Bundle ADR 0006 change for moved plugins: their stack, layout and GitHub settings are this repository's. Update that ADR when the first plugin moves.
