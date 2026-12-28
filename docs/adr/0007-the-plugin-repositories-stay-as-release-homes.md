---
status: proposed
---

# The plugin repositories stay, as the home of their releases

A moved plugin's repository, `hamelatoire-plugins/open-<name>`, keeps everything users and other code find there:

- **Its releases.** Installed plugins with the update check (Open Bass Pedalboard ADR 0051) read `https://github.com/hamelatoire-plugins/<repo>/releases/latest/download/latest.json`, and refuse a release URL outside that repository. The bundle reads `<repo>-plugins-<platform>.zip` from each repository's latest release (Open Plugins Bundle ADR 0007, 0009, 0010). Each website's `download.js` reads the same. So the release job here publishes each plugin's release **in the plugin's repository**, tagged `vX.Y.Z`, with the same assets as today, `latest.json` included.
- **Its website's address,** though the hub now serves it ([ADR 0016](0016-serving-the-websites-from-the-hub.md)). Before that, the plugin's repository served the site from its `gh-pages` branch, which stays there as the way back. See [Publishing the websites](#publishing-the-websites).
- **Its history.** The old `main` is kept as the branch `history`. `main` becomes a README that says where the code is, plus `COPYING`.

The release job uses a GitHub App installed on the organisation, with contents write access to the plugin repositories, through a secret here. A personal token would work, but would break when it expires and act as a person.

A release home isn't archived: an archived repository can't take a new release. Its ruleset blocks pushes to `main` and pull requests are turned off.

## Publishing the websites

[ADR 0016](0016-serving-the-websites-from-the-hub.md) replaced this for every site in `HUB_SITES`, which is all the live ones. It's still how a site taken off that list is published.

`.github/workflows/pages.yml` publishes the sites a merge to `main` changed, and a manual run publishes the plugin it names. `scripts/publish_site.py` assembles the site as the plugins' own workflows did, `site/` with the images of `docs/screenshots/` under `screenshots/`, and adds a commit to `gh-pages`. It never forces a push, does nothing when the site is the same, and replaces or removes only the files listed in the branch's `.published-files`, which it writes. A plugin with no `site/` or no release home is skipped with a notice, and so is everything while the App's client ID isn't set.

The release homes were set up to deploy Pages from their own `pages.yml` on `main`. Each one needs these settings changed once, by hand, after a first manual run here has created its `gh-pages` branch. Until then the site it already has stays up:

1. **Environments, `github-pages`:** allow the branch `gh-pages` to deploy, and remove `main`. Without the first, Pages may refuse the new branch. Without the second, the old `pages.yml` could still put the old site back until it is retired (ADR 0013).
2. **Pages, source:** "Deploy from a branch", `gh-pages`, `/ (root)`, in place of "GitHub Actions". A release home whose Pages was never turned on, such as open-lofi's, needs only this and the environment's branch.

The ruleset covers only `main`, so it doesn't block `gh-pages`.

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
