---
status: accepted (built)
---

# CI builds only what a change affects

A pull request builds and tests the **affected** plugins: those whose directory it changed, and those that depend, through `cargo metadata`, on a shared crate it changed. A change to the root `Cargo.toml`, `Cargo.lock`, `xtask/` or `.github/workflows/build.yml` affects every plugin. A change only to Markdown, `docs/` or a plugin's `site/` affects none, and the build jobs pass at once, as today.

- **The required checks keep their names:** `Build windows`, `Build linux` and `Build macos-universal`, one job per platform. Each builds every affected plugin in one `cargo xtask bundle <crate> <crate> … --release` and one `cargo test -p … --lib`, so the shared dependencies compile once per job, not once per plugin.
- **The self-hosted runners keep `target/`** between runs (the Mac mini and the x86_64 OrbStack Linux machine on it), so most runs compile only the changed crates. ARM64 Linux builds on GitHub's `ubuntu-22.04-arm`, so it doesn't queue for the Mac mini. A hosted runner restores `target/` from the Actions cache keyed on `Cargo.lock`.
- **A weekly run builds and tests every plugin,** so a plugin that nothing has touched for months still builds on the current toolchain.
- Pushes to `main` build the affected plugins, and only the released ones ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)) are packaged with installers and uploaded.

## Considered Options

- **One job per plugin (a matrix):** a failing plugin is easy to spot, but each job compiles the shared dependencies again, which is what this repository is meant to stop. The required checks would also be one per plugin.
- **Build everything, every time:** simplest and always right, but slower than today once more than a few plugins move in.

## Consequences

- A change to a shared crate used by 25 plugins builds 25 plugins in one job per platform. That is slower than one plugin, but faster than 25 repositories building from nothing.
- The affected set is computed from the files changed against the merge base, so a pull request that rebases onto a new nice-plug pin builds everything.
- If the affected-set script is wrong, a broken plugin can merge. The weekly full run is the safety net, and a pull request can ask for everything with the `build:all` label.
