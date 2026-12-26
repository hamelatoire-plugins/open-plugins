---
status: proposed
---

# Moving a plugin in, with its history

A plugin moves in one pull request, with every commit it had:

1. Merge or close its open pull requests and check its last release built.
2. In a fresh clone of the plugin's repository, `git filter-repo --to-subdirectory-filter plugins/<repo> --tag-rename '':'<repo>/'`. Its files move under `plugins/<repo>/`, and its `v0.3.0` tag becomes `<repo>/v0.3.0` ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)).
3. Here, on a branch: `git fetch <clone> main --tags`, then `git merge --allow-unrelated-histories FETCH_HEAD`.
4. In the same pull request: add it to the workspace's `members`, delete what the workspace holds once (`xtask/`, `.github/`, `Cargo.lock`, `.cargo/`), move its `bundler.toml` entry into the root one, point its nice-plug at `workspace = true`, and check that `cargo test -p <crate>` and `cargo xtask bundle <crate> --release` pass and that the bundles match the last release's names and layout. Merge the pull request with a merge commit, never a squash, which would fold the plugin's history into one commit. Squashing has been off in the repository's settings since 2026-12-26, after it did that to three more moves. Merge it by hand (`gh pr merge <n> --merge --author-email "$(git config user.email)"`), so that someone checks the history is there.
5. Once merged, turn the plugin's repository into a release home ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)) and transfer its open issues here with `gh issue transfer`, labelled `plugin:<repo>`.
6. In a pull request after the move, delete what the root now says for every plugin: its `.claude/skills/update-website/`, and in its `AGENTS.md` the pull request, licence and general real-time rules. Point its `cargo test` at `-p <crate>`.

Shared crates come after, in their own pull requests ([ADR 0005](0005-shared-crates-instead-of-copied-files.md)).

## The order

1. The empty and one-commit repositories (`open-amp-drive`, `open-octaver`, `open-fuzz`, `open-wah`, …): little to lose, and they prove the workspace and CI.
2. The released plugins with no copied code.
3. The plugins that share code with each other, by group: the compressors, the modulation plugins, the IR plugins.
4. Open Guitar Tuner, Open Bitcrusher, Open NAM Player and Open Cabinet Simulator, then Open Bass Pedalboard last, since it copies from all of them.

## What happened with open-tilt-eq

The first move, open-tilt-eq (PR #5), was squashed by auto-merge. `main` can't be rewritten, so its history can't be reconnected for `git log` or `git blame`: a merge that changes no file leaves git following `main`'s first parent. The tag `open-tilt-eq/history` keeps its original commits instead, and the plugin's own repository keeps them on its `history` branch ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)).

## Considered Options

- **Squash each plugin into one commit:** simpler, but `git blame` and the ADRs' links to commits stop working.
- **Everything at once:** one weekend, but no way to stop if CI or the release mirror misbehaves on the third plugin.

## Consequences

- `git log -- plugins/<repo>` shows the plugin's whole history. Commit hashes change, so a link to an old commit points at the plugin's repository, which keeps its history on a branch ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)).
- During the move, the family is split: some plugins here, some on their own. Both release the same way to the same places, so users see no difference.
