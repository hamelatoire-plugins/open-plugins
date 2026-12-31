---
status: proposed
---

# The plugin repositories stay, as the home of their releases

A moved plugin's repository, `hamelatoire-plugins/open-<name>`, keeps everything users and other code find there:

- **Its releases.** Installed plugins with the first update check (Open Bass Pedalboard ADR 0051; [ADR 0020](0020-publishing-releases-here.md) has the one that replaces it) read `https://github.com/hamelatoire-plugins/<repo>/releases/latest/download/latest.json`, and refuse a release URL outside that repository. The bundle reads `<repo>-plugins-<platform>.zip` from each repository's latest release (Open Plugins Bundle ADR 0007, 0009, 0010). Each website's `download.js` reads the same. So the release job here publishes each plugin's release **in the plugin's repository**, tagged `vX.Y.Z`, with the same assets as today, `latest.json` included.
- **Its website's address,** though the hub now serves it ([ADR 0016](0016-serving-the-websites-from-the-hub.md)). Before that, the plugin's repository served the site from its `gh-pages` branch, which stays there as the way back. See [Publishing the websites](#publishing-the-websites).
- **Its history.** The old `main` is kept as the branch `history`. `main` becomes a README that says where the code is, plus `COPYING`.

The release job uses a GitHub App installed on the organisation, with contents write access to the plugin repositories, through a secret here. A personal token would work, but would break when it expires and act as a person.

A release home that still takes releases isn't archived: an archived repository can't take a new one. Since 30 December 2026 none does, and all of them are archived ([ADR 0020](0020-publishing-releases-here.md)). Before that, its ruleset blocks pushes to `main` and `history`, and only collaborators can open pull requests. They aren't turned off altogether, because GitHub [doesn't say](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/disabling-pull-requests) whether the old ones, which release notes link to, can still be read then. [Retiring a release home](#retiring-a-release-home) says how it gets there.

## Publishing the websites

[ADR 0016](0016-serving-the-websites-from-the-hub.md) replaced this for every site in `HUB_SITES`, which is all the live ones. It's still how a site taken off that list is published.

`.github/workflows/pages.yml` publishes the sites a merge to `main` changed, and a manual run publishes the plugin it names. `scripts/publish_site.py` assembles the site as the plugins' own workflows did, `site/` with the images of `docs/screenshots/` under `screenshots/`, and adds a commit to `gh-pages`. It never forces a push, does nothing when the site is the same, and replaces or removes only the files listed in the branch's `.published-files`, which it writes. A plugin with no `site/` or no release home is skipped with a notice, and so is everything while the App's client ID isn't set.

The release homes were set up to deploy Pages from their own `pages.yml` on `main`. Each one needs these settings changed once, by hand, after a first manual run here has created its `gh-pages` branch. Until then the site it already has stays up:

1. **Environments, `github-pages`:** allow the branch `gh-pages` to deploy, and remove `main`. Without the first, Pages may refuse the new branch. Without the second, the old `pages.yml` could still put the old site back until it is retired (ADR 0013).
2. **Pages, source:** "Deploy from a branch", `gh-pages`, `/ (root)`, in place of "GitHub Actions". A release home whose Pages was never turned on, such as open-lofi's, needs only this and the environment's branch.

The ruleset covers only `main`, so it doesn't block `gh-pages`.

## Retiring a release home

After a plugin's first release from here (ADR 0013), `scripts/retire_home.py` makes these changes. Its docstring lists them, in an order that leaves a working repository wherever it stops. The owner decides when, one release home at a time.

1. **Dry run,** which changes nothing. In a checkout of an up-to-date `main`:

   ```sh
   scripts/retire_home.py open-gate
   ```

   It prints what it would change, or why the release home isn't ready: no release from here, a `latest.json` or website that doesn't answer, code or pull requests that are only there, or a page that shows a file its `main` would lose.

   Its `main` has to be the commit that moved here, with one exception: a single commit after it that only removes `.github/dependabot.yml`. Dependabot was turned off that way in all 36 live release homes on 28 December 2026, after their code had moved, and there is nothing in it to bring here. Any other file, any other change to that one, or a second commit is still refused. `history` keeps the old `main` with that commit.
2. **Retire it,** with `gh` signed in as an administrator:

   ```sh
   scripts/retire_home.py open-gate --apply
   ```

   At the end it checks that the releases, tags, `latest.json` and website are as they were. If it stops, run it again: it skips what is done.

**To undo it,** go backwards. Nothing was deleted, so any part can be undone alone.

1. **The ruleset.** In the repository's settings, Rules, "Protect main", open its history and restore the version from before the retirement. To change only the README, also take the required builds out of the restored version: no pull request can get them until the workflows are back.
2. **Pull requests,** open to everyone again:

   ```sh
   gh api --method PATCH repos/hamelatoire-plugins/open-gate -f pull_request_creation_policy=all
   ```

3. **The code,** by a pull request that puts `history` back in `main`. In a clone of the release home:

   ```sh
   git switch -c undo-retirement origin/main
   git restore --source=origin/history --staged --worktree :/
   git commit -m "Bring the code and its workflows back"
   ```

   Commit with the owner's address (`AGENTS.md`), push, and merge it with no release label. Its workflows then run again, except one that was disabled by hand, such as Open De-Esser's `Build`. From then on a merge there can release the plugin a second time, which ADR 0013 rules out.

After steps 1 and 2 alone, `scripts/retire_home.py open-gate --apply` retires it again. After step 3 it stops, because `main` is no longer the commit that `history` keeps: revert that step's pull request first.

## Considered Options

- **Deploy to each release home's Pages from here with `actions/deploy-pages`:** no `gh-pages` branch and no setting to change, but that deployment needs an identity token GitHub issues only to a workflow running in the same repository.
- **Start the release home's own `pages.yml` with the new files:** Pages keeps its settings, but the site's source would have to be in the release home's `main`, which its ruleset protects, and its workflows have to go (ADR 0013).
- **Move the releases here and archive the plugin repositories:** one place for everything, but every installed plugin's update check, every site's download button and the bundle would point at a repository that never releases again. The installed plugins can't be fixed.
- **Redirect by renaming:** GitHub redirects a renamed repository, but only one of 70 could be renamed to `open-plugins`.

## Consequences

- Nothing a user has installed, bookmarked or saved changes. The bundle needs no change.
- Stars and watchers stay on the plugin repositories. Watching a release home still notifies of its releases.
- Every plugin's release costs one extra API upload per asset. A release that fails half-way is rerun from the workflow. The rerun skips a release that is already published, but only if its notes name the same source commit and it has every asset; it never overwrites one ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)). A draft left by an upload that stopped is deleted by hand first.
- The release homes still count as 70 repositories in the organisation, with no code.
