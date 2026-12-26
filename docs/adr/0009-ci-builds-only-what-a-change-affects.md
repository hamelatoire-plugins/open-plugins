---
status: accepted (built)
---

# CI builds only what a change affects

A pull request builds and tests the **affected** plugins: those whose directory it changed, and those that depend, through `cargo metadata`, on a shared crate it changed. A change to the root `Cargo.toml`, `xtask/`, `.github/workflows/build.yml` or a script the build runs affects every plugin. A change only to Markdown, `docs/`, a plugin's `site/` or a script no build runs affects none, and the build jobs pass at once, as today.

- **`Cargo.lock` and `bundler.toml` are compared entry by entry.** `Cargo.lock` affects the plugins whose dependencies changed, direct or not, and `bundler.toml` those whose entries changed, so a plugin's move ([ADR 0006](0006-moving-a-plugin-in-with-its-history.md)) builds only that plugin. If either can't be compared, or a dependency of `xtask` changed, every plugin is affected. `release:all-affected` ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)) uses the same comparison without the dev-dependencies, so everything it releases has been built.
- **A script affects every plugin unless `scripts/affected.py` lists it as one no build runs,** so a new script is safe by default. The scripts' own tests run on every change.
- **The required checks keep their names:** `Build windows`, `Build linux` and `Build macos-universal`, one job per platform. Each builds every affected plugin in one `cargo xtask bundle <crate> <crate> … --release` and one `cargo test -p … --lib`, so the shared dependencies compile once per job, not once per plugin.
- **Every platform builds on GitHub's runners,** which are free for a public repository. macOS uses `macos-26`, on Apple silicon, which tests the Intel half under Rosetta. Each job restores `target/` from the Actions cache keyed on `Cargo.lock`.
- **A weekly run builds and tests every plugin,** so a plugin that nothing has touched for months still builds on the current toolchain.
- Pushes to `main` build the affected plugins, and only the released ones ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)) are packaged with installers and uploaded.
- **Linting is its own workflow,** `lint.yml`, on a hosted Linux runner: actionlint on the workflows, and rustfmt and Clippy, through `scripts/lint.py`, on `xtask`, every shared crate and the plugins cleaned up so far. It runs in full on every pull request, so a change to it, to `scripts/lint.py` or to `.github/actionlint.yaml` affects no plugin.

## Considered Options

- **One job per plugin (a matrix):** a failing plugin is easy to spot, but each job compiles the shared dependencies again, which is what this repository is meant to stop. The required checks would also be one per plugin.
- **Build everything, every time:** simplest and always right, but slower than today once more than a few plugins move in.
- **macOS on our own Mac mini,** as at first: it kept `target/` between runs, but built one job at a time, so every pull request waited for it, up to 90 minutes. It also ran pull request code on a personal computer.

## Consequences

- A change to a shared crate used by 25 plugins builds 25 plugins in one job per platform. That is slower than one plugin, but faster than 25 repositories building from nothing.
- The affected set is computed from the files changed against the merge base, so a pull request that rebases onto a new nice-plug pin builds everything.
- If the affected-set script is wrong, a broken plugin can merge. The weekly full run is the safety net, and a pull request can ask for everything with the `build:all` label.
- GitHub can run short of Mac runners, and cancels a job that has waited 15 minutes for one. `Build macos-universal` is a required check, so that job is then rerun.
