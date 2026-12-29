---
status: accepted (built)
---

# CI builds only what a change affects

A pull request builds and tests the **affected** plugins: those whose directory it changed, and those that depend, through `cargo metadata`, on a shared crate it changed. A change to the root `Cargo.toml`, `xtask/`, `.github/workflows/build.yml` or a script the build runs affects every plugin. A change only to Markdown, `docs/`, a plugin's `site/` or a script no build runs affects none, and the build jobs pass at once, as today.

- **`Cargo.lock` and `bundler.toml` are compared entry by entry.** `Cargo.lock` affects the plugins whose dependencies changed, direct or not, and `bundler.toml` those whose entries changed, so a plugin's move ([ADR 0006](0006-moving-a-plugin-in-with-its-history.md)) builds only that plugin. If either can't be compared, or a dependency of `xtask` changed, every plugin is affected. `release:all-affected` ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)) uses the same comparison without the dev-dependencies, so everything it releases has been built.
- **A script affects every plugin unless `scripts/affected.py` lists it as one no build runs,** so a new script is safe by default. The scripts' own tests run on every change.
- **The required checks keep their names:** `Build windows`, `Build linux` and `Build macos-universal`, one job per platform. Each builds every affected plugin in one `cargo xtask bundle <crate> <crate> … --release` and one `cargo test -p … --lib`, so the shared dependencies compile once per job, not once per plugin.
- **Every platform builds on GitHub's runners,** which are free for a public repository. macOS uses `macos-26`, on Apple silicon, which tests the Intel half under Rosetta. Each job restores `target/` from the Actions cache keyed on `Cargo.lock`.
- **A pull request usually only runs the affected tests, on Linux.** It bundles, packages and validates nothing, and the Windows, ARM64 and macOS jobs pass without building, so a merge doesn't wait for release builds or for one of GitHub's few Macs. It does build, package and validate, on Linux, ARM64 and macOS, if it changes the packaging or the build (a plugin's `au/`, `installer/macos/`, `installer/app/` or `packaging.toml`, `packaging/`, `xtask/`, `build.yml` or a script the build runs) or has the `build:all` label. Releases, the nightly and weekly runs and a manual run build every platform.
- **A weekly run builds and tests every plugin,** so a plugin that nothing has touched for months still builds on the current toolchain.
- **A push to `main` that releases nothing only runs the affected tests, on Linux,** which catches two pull requests that pass apart and fail together. One that releases a plugin builds the affected plugins on every platform, and packages the released ones with installers and uploads them ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)).
- **A nightly run builds and tests on every platform what has changed since the last scheduled run that passed,** so a night that fails, or gets no Mac, is made up by the next. It makes no installers. The weekly run takes its place on Mondays. Neither waits in `main`'s queue, and nor does a manual run on a branch, so a release doesn't wait for them.
- **Installers without a release are made on demand,** by a manual run of `build.yml` that names the plugins, from `main` or any branch: `gh workflow run build.yml --ref <branch> -f plugins="open-limiter open-gate"`. It builds their Windows installers, and builds and checks their Linux packages. It makes the macOS installers only with `-f macos=true`. It doesn't wait in `main`'s queue.
- **Those installers can't pass for a release.** The run makes no tag, release, release zip or `latest.json`, and skips the release job even when run on a release tag. The downloads are named `unreleased-installers-*` and kept for 7 days, and each file's name starts with `unreleased-` and its commit. The plugin keeps the version in its `Cargo.toml`, 0.1.0, so any release above that updates it.
- **Linting is its own workflow,** `lint.yml`, on a hosted Linux runner: actionlint on the workflows, and rustfmt and Clippy, through `scripts/lint.py`, on `xtask`, every shared crate and the plugins cleaned up so far. It also checks the form of every ADR, through `scripts/adr_lint.py`. It runs in full on every pull request, so a change to it, to either script or to `.github/actionlint.yaml` affects no plugin.

## Considered Options

- **One job per plugin (a matrix):** a failing plugin is easy to spot, but each job compiles the shared dependencies again, which is what this repository is meant to stop. The required checks would also be one per plugin.
- **Build everything, every time:** simplest and always right, but slower than today once more than a few plugins move in.
- **macOS on our own Mac mini,** as at first: it kept `target/` between runs, but built one job at a time, so every pull request waited for it, up to 90 minutes. It also ran pull request code on a personal computer.
- **Build macOS on every pull request,** as at first: it catches a Mac-only fault before the merge, but the check is required, and in December 2026 it waited over an hour for a runner.
- **Bundle and package Linux on every pull request,** as at first: it catches a fault in a release build or a package before the merge. But in December 2026 an ordinary change to one plugin took 8 to 17 minutes, of which the tests were under one, and the packaging scripts it tried hadn't changed.
- **Build every platform on every push to `main`,** as at first: a fault on one platform is tied to one merge. But pushes to `main` run one at a time, and each waited for a Mac. On 29 December 2026 one waited over 10 hours to start, eight in the last day had failed only because GitHub had no Mac for them, and about 20 were cancelled, so their merges were never built on every platform.
- **Installers for the plugins every merge changed:** a broken installer would be found without anyone asking. But the pushes to `main` of 26 and 27 December 2026 mostly waited 4 to 20 hours for their turn, then took up to 104 minutes on Windows and 147 on macOS, and 11 were waiting at once. The installers would come long after the merge, and make the queue longer.
- **Only Windows and Linux installers on every merge:** no more work for the Macs, but they would wait in the same queue, and most would never be downloaded.
- **A workflow of its own for installers:** `build.yml` would stay as it was, but its build and Linux package jobs would be copied.

## Consequences

- A change to a shared crate used by 25 plugins builds 25 plugins in one job per platform. That is slower than one plugin, but faster than 25 repositories building from nothing.
- The affected set is computed from the files changed against the merge base, so a pull request that rebases onto a new nice-plug pin builds everything.
- If the affected-set script is wrong, a broken plugin can merge. The weekly full run is the safety net, and a pull request can ask for everything with the `build:all` label.
- A fault that shows only on Windows, macOS or ARM64, in a release build, or in clap-validator can merge. The nightly run finds a fault in a build, and the weekly run one that only clap-validator sees. Several merges can be in one night, so finding the one at fault can take a look through them. A plugin isn't released unless every platform builds. For a change that could cause one, such as a new nice-plug pin, run `build.yml` by hand on the branch.
- A broken installer is still found late unless someone asks for one. For a change to a plugin's packaging or to `packaging/`, make installers from the branch before merging.
- With `macos=true`, the Linux packages wait for the Mac build too, since they come after every platform's build.
- An unreleased installer replaces a newer release on Windows and macOS, but Linux package managers can refuse to go back a version: remove the release first. If its update check is on, the plugin then says that a new version is out, which leads back to the release.
- GitHub can run short of Mac runners, and fails a job that has waited too long for one. That job is then rerun.
