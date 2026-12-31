# Open Plugins

The monorepo for the hamelatoire-plugins family: every plugin's source in one Cargo workspace. Plugins are still moving in, and the files they copied from each other are becoming shared crates.

## Read before you start

- **Changing a plugin:** `plugins/<repo>/AGENTS.md`. Its rules add to these.
- **Creating a plugin:** `docs/new-plugin.md`.
- **Changing what an ADR covers:** that ADR. An ADR number in a plugin's files is that plugin's own, in `plugins/<repo>/docs/adr/`, and one in the bundle's files is the bundle's, in `bundle/docs/adr/`; an ADR number anywhere else is in the root `docs/adr/`. A `proposed` ADR may be unbuilt or only partly built: check the code.
- **Writing code, tests, an ADR or other docs:** `docs/coding-standards.md`.
- **Writing or restructuring an engine, its settings, a switch or mode, a file loader, or anything the audio thread shares with the editor:** `docs/design-patterns.md`, the shape we prefer for each and an exemplar.
- **Picking what to do next, or finishing something on the plan:** `docs/roadmap.md`. Its opening line says how to record a finished item.
- **An unfamiliar word,** such as release home, move or saved identity: `docs/glossary.md`.

## Commands

Run from the root. A crate's name is in its `Cargo.toml` and often differs from its directory's: `plugins/open-loudness-meter` is `loudness`.

```sh
cargo test -p <crate> --lib                      # one plugin's or shared crate's tests
cargo xtask bundle -p <crate> -p <crate> --release   # bundles into target/bundled/
cargo test --release -p <crate> --lib takes_this_long -- --ignored --nocapture   # what a plugin costs
python3 -m unittest discover -s scripts          # the scripts' tests, and that no identity is shared or changed
actionlint .github/workflows/*.yml               # the workflows
scripts/lint.py                                  # rustfmt and Clippy, on what CI checks
scripts/adr_lint.py                              # the ADRs' names, status, titles and links
scripts/affected.py --base main                  # what CI would build for this branch
```

## Where things are

Each script's docstring and each workflow's opening comment say what it does and how to run it.

- `plugins/<repo>/`: one plugin, named after its repository, with its own `docs/adr/`, `site/`, and a `packaging.toml` if it has packages (ADR 0004, ADR 0015).
- `crates/<name>/`: code shared by two or more plugins (ADR 0005).
- `bundle/`: the bundle's source, with its own `AGENTS.md` and `docs/adr/`, built and released by `bundle.yml` with `scripts/bundle_release.py`, as this repository's latest release (ADR 0011).
- **The test every plugin passes:** `crates/conformance`, with `scripts/test_conformance.py` for who runs it (ADR 0014).
- `bundler.toml`: every plugin's bundle name, keyed by crate name.
- **Moving a plugin in:** `scripts/move-plugin.sh <repo>` (ADR 0006).
- **What CI builds, tests and lints:** `build.yml` with `scripts/affected.py`, and `lint.yml` with `scripts/lint.py` and, for the ADRs, `scripts/adr_lint.py` (ADR 0009). A plugin joins `LINTED_PLUGINS` in the pull request that cleans it up.
- **A pull request's `plugin:`, `crate:` and `area:` labels:** set by `labels.yml` with `scripts/pr_labels.py`, and corrected on every push, so don't set them by hand (ADR 0009).
- **A merge cancels the builds it makes pointless,** never one that releases: `cancel-superseded.yml` and `bundle.yml` (ADR 0009).
- **Releases:** `scripts/release_plan.py`, `set_version.py`, `package.py`, `check_assets.py` and `publish_release.py`, run by `build.yml` (ADR 0007, ADR 0008).
- **Retiring a release home** after its plugin's first release from here: `scripts/retire_home.py <repo>`, a dry run unless it's given `--apply`, which only the owner decides (ADR 0007).
- **Installers to try without a release:** `gh workflow run build.yml --ref <branch> -f plugins="open-limiter"`, with `-f macos=true` for macOS too, which can wait hours for a Mac. They are the run's `unreleased-installers-*` downloads (ADR 0009).
- **The identity registry:** `packaging/identities.json`, every plugin's CLAP and VST3 IDs and packaging identities, checked by `scripts/identities.py` (ADR 0010). For a new or never released plugin, `scripts/identities.py --record` updates it.
- **Which release is each plugin's newest:** `updates.yml` with `scripts/update_files.py`, served as this repository's Pages (ADR 0020).
- **Websites:** the hub serves them (ADR 0016), and its own page, with a card per plugin, is `hub/`. `hub-cards.yml` opens an issue when a release needs a card changed, and `scripts/hub_cards.py --write` switches one from "Coming soon" to Download. `pages.yml` starts its build, which runs `scripts/hub_site.py`, for the sites in `HUB_SITES` in `scripts/publish_site.py`. `scripts/patch_notes.py` makes a site's patch notes page from its releases (ADR 0021). `website/look.css` is the look of every site and the hub, and a site's own `style.css` sets only its accent (ADR 0023). After a release, the `update-website` skill brings a plugin's `site/` up to date.
- **Packaging scripts:** `packaging/` builds every Audio Unit, installer and Linux package, for the plugins with a `packaging.toml`; `packaging/README.md` says how to run them (ADR 0015).

## Rules

- **The audio thread is real-time safe:** nothing in `process` allocates, locks, waits or does I/O.
- **Saved identities never change,** in a move or after it: CLAP and VST3 IDs, AU codes, parameter, enum variant and persist IDs, preset keys, installer `AppId`s, package identifiers (ADR 0010). Renaming one breaks saved sessions and installs, so add new ones beside the old ones.
- **Presets are `crates/presets`** (the crate `user_presets`), shared by 26 plugins; a plugin's own `src/presets.rs` holds only its factory presets and its `KEPT` list. User presets are in the crate too: keep plugin-specific code out of it, and never change its file format, folders or the `user-preset` key. Open Pad Sampler has a version of its own. To add it to another plugin, follow the steps in `plugins/open-lofi/docs/adr/0016-user-presets.md`.
- **One nice-plug pin** in the root `Cargo.toml`, for every plugin (ADR 0001).
- **Shared DSP crates don't depend on nice-plug** (ADR 0005).
- **Releases are published here,** tagged `<repo>/vX.Y.Z`, with the asset names the bundle reads. `RELEASED`, in `scripts/update_files.py`, says so for each plugin: `archived` if its release home is archived and keeps its older releases, `here` if it has none, and `both` for open-bass-pedalboard, which is still published in its release home too (ADR 0020). Once a plugin is released from here, only this repository releases it (ADR 0013).
- **Release homes are archived, never deleted:** old copies and links still read them (ADR 0013). Only open-bass-pedalboard's is live, until its next release.
- **Tags here are `<repo>/vX.Y.Z`.** A release label releases every plugin whose directory the pull request changed; `release:all-affected` also releases the users of a changed shared crate, except those never released (ADR 0008). Leave release labels and `build:all` to the user unless they name one.
- **Website addresses never change:** each plugin's site stays at `hamelatoire-plugins.github.io/<repo>/` (ADR 0011).
- **A move is its own pull request**, with history, and changes no code beyond the workspace wiring (ADR 0006).
- **GPL-3.0-or-later**, and only GPL-compatible dependencies (ADR 0002).

## Pull requests

- **Merge every pull request with a merge commit:** `gh pr merge <n> --merge`, or `--auto --merge`. Squashing is turned off in the repository's settings, because it dropped the history of three plugin moves (PRs #39, #46 and #47). The merge commit takes the pull request's title, which is its line in the release notes. A plugin's move is still merged by hand (ADR 0006).
- **Every `gh pr merge` sets the author:** `--author-email "$(git config user.email)"`. GitHub otherwise authors the merge with the account's commit email, which put a work address in public commits.
- **Commit with the owner's address in `git config user.email`,** not the GitHub noreply address. This replaces the noreply rule in the plugins' own files. The repository is public: any other personal address, local paths and credentials stay out of commits.
- **Stage files by exact path.**
- **Keep the [project board](https://github.com/orgs/hamelatoire-plugins/projects/1) in step with `docs/roadmap.md`,** which is the source: one card per open item. Add a card when you add an item, and change it when the item changes. Set its status as the work moves: `In progress` when you start, `In review` when the pull request opens, `Done` when it merges. Use `gh project item-list`, `item-create` and `item-edit` (project 1, owner `hamelatoire-plugins`). If you can't reach the board, say so in the pull request.
- **Show visible changes with screenshots** in the description, or say there's nothing visible. If a plugin's window visibly changes, retake its `docs/screenshots/` in the same pull request (ADR 0023).
- **A pull request only runs the tests, on Linux** (ADR 0009): `Build windows` and `Build macos-universal` pass without building, and nothing is bundled. Linux, ARM64 and macOS are built and packaged if the pull request changes packaging, scripts or build files, or has the `build:all` label, but the tests still run only on Linux. For a change that could break a platform in another way, run `build.yml` by hand on the branch; that builds and tests every plugin on every platform.
- **Nothing is tested or linted again after a merge** (ADR 0009). A push to `main` builds only the plugins it releases. The nightly run builds and tests what changed, on every platform.
- **The "Protect main" ruleset requires `Build windows`, `Build linux` and `Build macos-universal` by name.** Renaming one of those jobs means updating the ruleset.
