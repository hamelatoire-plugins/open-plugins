# Open Plugins

The monorepo for the hamelatoire-plugins family: every plugin's source in one Cargo workspace, with the code they used to copy as shared crates. It is being set up: the workspace and CI are built (ADRs 0001, 0002, 0004, 0009), the other ADRs are `proposed`, and the plugins are moving in. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. `docs/roadmap.md` is the plan and what's left: work from it, and tick items off in the pull request that does them. `docs/coding-standards.md` is how code, tests and docs are written here: follow it. `docs/glossary.md` says what the words in these docs mean.

## Commands

```sh
cargo test -p <crate> --lib                      # one plugin's or shared crate's tests
cargo xtask bundle -p <crate> -p <crate> --release   # bundles into target/bundled/
python3 -m unittest discover -s scripts          # the scripts' tests
actionlint .github/workflows/*.yml               # the workflows
scripts/lint.py                                  # rustfmt and Clippy, on what CI checks
scripts/affected.py --base main                  # what CI would build for this branch
scripts/identities.py                            # no two plugins share an identity
```

## Where things are

- `Cargo.toml`: the workspace, its members (`xtask`, `plugins/*`, `crates/*`), the one nice-plug pin under `[workspace.dependencies]` and the release profile (ADR 0001, ADR 0004).
- `bundler.toml`: every plugin's bundle name, keyed by crate name. A move adds the plugin's entry.
- `scripts/move-plugin.sh <repo>`: moves a plugin in with its history and wires it to the workspace (ADR 0006). Merge its pull request with a merge commit.
- `scripts/release_plan.py`, `scripts/set_version.py`, `scripts/package.py` and `scripts/check_assets.py`: which plugins a merge or tag releases and as which version, the version stamp, each plugin's release zips and `latest.json`, and the check that a release never drops a kind of asset its last one had (ADR 0007, ADR 0008).
- `scripts/publish_release.py`: publishes a plugin's release in its release home with its notes, then tags this repository; safe to rerun (ADR 0007, ADR 0008).
- `scripts/publish_site.py`: commits a plugin's `site/` and screenshots to the `gh-pages` branch of its release home; `.github/workflows/pages.yml` runs it for the sites a merge to `main` changed, or for one plugin by hand (ADR 0007, ADR 0011). To try it, `scripts/publish_site.py push <repo> --remote <a bare repository>`.
- `scripts/identities.py`: fails if two plugins here share a CLAP ID, VST3 class ID, AU code, installer `AppId` or bundle name. Its test, `identities_are_unique`, runs with the scripts' tests in every CI run (ADR 0010).
- `scripts/affected.py`: which plugins and crates a change affects; `.github/workflows/build.yml` builds and tests those, one job per platform (ADR 0009).
- `.github/workflows/lint.yml` and `scripts/lint.py`: actionlint on the workflows, and rustfmt and Clippy on `xtask`, every shared crate and the plugins in `LINTED_PLUGINS`. A plugin joins that list in the pull request that cleans it up (ADR 0009).
- `scripts/plugin_root.py` and `scripts/plugin_installers.py`: run a plugin's own `au/` and `installer/` scripts from the workspace, as `build.yml` does for the plugins it packages (ADR 0012). To run one by hand: `cargo xtask bundle -p <crate> --release`, then `scripts/plugin_root.py <repo>`, then the script.
- `plugins/<repo>/`: one plugin, named after its repository, with its own `AGENTS.md`, `docs/adr/`, `site/` and installers (ADR 0004). Read the plugin's `AGENTS.md` before changing it; its rules still apply.
- `crates/<name>/`: code shared by two or more plugins (ADR 0005).
- `docs/adr/`: decisions about the repository as a whole. A plugin's own ADRs stay in its directory with their old numbers.

## Rules

- **One nice-plug pin** in the root `Cargo.toml`, for every plugin (ADR 0001).
- **Releases go to the plugin's own repository**, tagged `vX.Y.Z`, with `latest.json` and the asset names the bundle reads. Never archive or delete a plugin's repository: installed plugins check it for updates (ADR 0007). Archiving waits for roadmap stage 6, and deleting never comes (ADR 0013). Once a plugin is released from here, only this repository releases it.
- **Tags here are `<repo>/vX.Y.Z`.** A release label releases every plugin whose directory the pull request changed; `release:all-affected` also releases the users of a changed shared crate (ADR 0008). Leave labels to the user unless they name one.
- **Website addresses never change:** each plugin's site stays at `hamelatoire-plugins.github.io/<repo>/`, published to its release home (ADR 0011).
- **Saved identities never change** in a move: CLAP and VST3 IDs, AU codes, parameter and persist IDs, preset keys, installer `AppId`s, package identifiers (ADR 0010).
- **Shared DSP crates don't depend on nice-plug** and are real-time safe (ADR 0005).
- **A move is its own pull request**, with history, and changes no code beyond the workspace wiring (ADR 0006).
- **GPL-3.0-or-later**, and only GPL-compatible dependencies (ADR 0002).

## Pull requests

- **Squash every pull request**, including with auto-merge: `gh pr merge --auto --squash`. The one exception is a plugin's move (ADR 0006), which is merged with a merge commit so the plugin's history stays. Rebase merging is off.
- **Never turn on auto-merge for a move.** Auto-merge uses the method picked last, which is squash here; PR #5 was squashed that way. Merge a move by hand: `gh pr merge <n> --merge`.
- **Every `gh pr merge` sets the author:** `--author-email 9772365+Hamelatoire@users.noreply.github.com`. GitHub authors a merge it makes with the account's commit email, which put a personal address in public commits.
- Commit with the GitHub noreply address. The repository will be public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
