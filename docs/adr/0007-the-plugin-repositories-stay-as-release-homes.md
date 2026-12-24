---
status: proposed
---

# The plugin repositories stay, as the home of their releases

A moved plugin's repository, `hamelatoire-plugins/open-<name>`, keeps everything users and other code find there:

- **Its releases.** Installed plugins with the update check (Open Bass Pedalboard ADR 0051) read `https://github.com/hamelatoire-plugins/<repo>/releases/latest/download/latest.json`, and refuse a release URL outside that repository. The bundle reads `<repo>-plugins-<platform>.zip` from each repository's latest release (Open Plugins Bundle ADR 0007, 0009, 0010). Each website's `download.js` reads the same. So the release job here publishes each plugin's release **in the plugin's repository**, tagged `vX.Y.Z`, with the same assets as today, `latest.json` included.
- **Its website.** `plugins/<repo>/site/` is pushed to the `gh-pages` branch of the plugin's repository, which serves it at the same address as today.
- **Its history.** The old `main` is kept as the branch `history`. `main` becomes a README that says where the code is, plus `COPYING`.

The release job uses a GitHub App installed on the organisation, with contents write access to the plugin repositories, through a secret here. A personal token would work, but would break when it expires and act as a person.

A release home isn't archived: an archived repository can't take a new release. Its ruleset blocks pushes to `main` and pull requests are turned off.

## Considered Options

- **Move the releases here and archive the plugin repositories:** one place for everything, but every installed plugin's update check, every site's download button and the bundle would point at a repository that never releases again. The installed plugins can't be fixed.
- **Redirect by renaming:** GitHub redirects a renamed repository, but only one of 70 could be renamed to `open-plugins`.

## Consequences

- Nothing a user has installed, bookmarked or saved changes. The bundle needs no change.
- Stars and watchers stay on the plugin repositories. Watching a release home still notifies of its releases.
- Every plugin's release costs one extra API upload per asset. A release that fails half-way is rerun from the workflow. The rerun skips a release that is already published, but only if its notes name the same source commit and it has every asset; it never overwrites one ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)). A draft left by an upload that stopped is deleted by hand first.
- The release homes still count as 70 repositories in the organisation, with no code.
