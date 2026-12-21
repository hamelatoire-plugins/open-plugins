---
status: accepted (built)
---

# Rust and nice-plug, pinned once for every plugin

Every plugin in the family is Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug) and an egui editor (Open Bass Pedalboard ADR 0001, Open Plugins Bundle ADR 0006). Today each of about 70 repositories pins the same nice-plug commit in its own `Cargo.toml`, and a bump is one pull request per repository. Here the workspace's root `Cargo.toml` pins nice-plug, nice-plug-egui and egui once under `[workspace.dependencies]`, and each plugin takes them with `nice-plug.workspace = true`. One `Cargo.lock` holds every plugin's dependency versions.

## Considered Options

- **A pin per plugin, as now:** a plugin could stay behind on an old nice-plug, but no plugin has needed to, and keeping 70 pins in step is what this repository is for.

## Consequences

- A nice-plug bump is one pull request, which builds and tests every plugin ([ADR 0009](0009-ci-builds-only-what-a-change-affects.md)).
- A plugin that has to stay on an older nice-plug can't live in the workspace. Record it as an exception in that plugin's ADRs and keep it in its own repository.
- egui stays a direct dependency, on the version nice-plug-egui uses.
