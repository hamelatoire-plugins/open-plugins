---
status: proposed
---

# Every plugin is released from here, and only from here

Once a plugin has moved in, its releases come only from this repository's release job ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)), published to the plugin's own repository, its release home ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)). What that leaves to decide:

- **One release App.** A GitHub App on the organisation, with contents write access to the release homes. Its client ID is the `RELEASE_APP_CLIENT_ID` variable of the repository, not of an environment, so `pages.yml` can see whether the App exists before it asks for the environment, and its key the `RELEASE_APP_PRIVATE_KEY` secret of the `release` environment here, which only `main` and `<repo>/v*` tags may use. The release job asks it for a token for one repository at a time. `pages.yml` uses the same App, to start the hub's build.
- **A release home stops releasing on its own** when its plugin's first release from here is published. In that pull request to the release home: its `main` becomes the pointer README and `COPYING`, with the old `main` kept as `history` (ADR 0007); its workflows and `dependabot.yml` go, so a merge or a dependency bump there can't publish or open pull requests nobody will merge; and its ruleset blocks pushes to `main`. `scripts/retire_home.py` does it ([how](0007-the-plugin-repositories-stay-as-release-homes.md#retiring-a-release-home)). Until a plugin's first release from here, a fix that can't wait can still ship from its release home's own workflow, and the same change is made here.
- **A plugin created here gets its release home before its first release.** Its repository, `hamelatoire-plugins/<repo>`, is created by hand with a README pointing here, and the App's installation covers it (all repositories, or the list it's given). The App isn't given the right to create repositories: that would let a release job make any repository in the organisation.
- **A release is cut when a change is worth an update notice.** Every release shows an update notice in every installed copy, so there is no release train, and a pull request carries a release label only when a user would want what it changes. Release notes are the subjects of the commits that changed the plugin's directory since its last tag, which the release job writes; a pull request's title is its commit on `main`, so it's written for the people who read the notes.
- **A shared-crate change releases nothing by default** (ADR 0008). One that fixes something users hear or hit, a crash, a wrong sound, a host refusing the plugin, is released on purpose with `release:all-affected`. Anything else reaches each plugin with its next release.
- **The first release from here is a patch of one released plugin**, checked end to end: its update check sees `latest.json`, its site's download button gets the new assets, and the bundle picks it up in its next daily run. The others follow as they have changes worth releasing.

## In the end, the release homes are archived, never deleted

The goal is one repository with code, this one, and the release homes archived: read-only, with their releases, sites and stars still where users found them. Deleting one would break every installed copy's update check, which reads only that repository's releases, take its website down, and break every link to its old downloads, so they are never deleted.

A release home can only be archived once nothing needs to write to it. In order:

1. **The websites move out, keeping their addresses.** The hub serves each site at `hamelatoire-plugins.github.io/<repo>/`, once the plugin's repository turns its own Pages off ([ADR 0016](0016-serving-the-websites-from-the-hub.md)). Pages has to be off before the archive, which makes its settings read-only.
2. **Releases move here, with a new update address.** Each plugin's releases are published here, tagged `<repo>/vX.Y.Z`, and its `latest.json` is served from an address that doesn't need a repository per plugin, such as the hub's `/<repo>/latest.json`. The update check in its next release reads that address, and accepts downloads from this repository. The bundle reads the same.
3. **A last release in each release home**, the release that brings the new update check, so every copy that updates at all moves to the new address.
4. **A wait of a year or more**, so that few installed copies still check the old address. A copy that is never updated keeps working; it just stops seeing new releases.
5. **Archive each release home.** Its README says where the plugin is now.

Until step 3, every release home stays live and takes each plugin's releases, as above.

The owner dropped the wait of step 4 on 30 December 2026. The last release in each release home already has the new check, so an old copy is still offered it, and once updated hears of every newer one. What it loses is one step: it's sent to that release first, not to the newest. Open Bass Pedalboard's went last, once its v0.8.0 had the new check. It was archived without being retired, by the owner's decision: its old code is still in its `main`, and three branches that were never merged stay readable there, `claude/research-headphones`, `claude/v07-oversampling-cpu` and `next-0.7`.

### A plugin that was never released can go first

No installed copy, download link or bundle reads the repository of a plugin that never had a release, so it doesn't wait for the steps above. The owner decided this on 28 December 2026. Before the archive:

1. Everything in its `main` and its other branches is in this repository, but for the files the workspace replaces, such as its workflows and `Cargo.lock`.
2. It has no release, and no open issue or pull request.
3. Its own Pages is off, so the hub can serve its website.
4. Its README points here. The old code stays below it as it was.

The plugin is then released only here, which waits until the bundle reads the new address ([ADR 0020](0020-publishing-releases-here.md), step 7). Unarchiving the repository undoes all of this.

All 32 were archived on 28 December 2026, Open Fuzz first as a trial. The websites they had kept answering. Open Tilt EQ's first commits are only in its old repository, because its move was squashed.

## Considered Options

- **Keep each release home's own workflow alive as a fallback:** two places that can release one plugin would race for the same version, and the old one builds code that is no longer its `main`.
- **Let the release job create a missing release home:** no step by hand, but the App would need administration rights on the whole organisation.
- **A release train**, everything that changed released on a schedule: fewer decisions, but every user would see an update notice for changes they can't hear, every time.
- **Delete the release homes once everything has moved:** one repository instead of about 70, but every installed copy would stop getting updates, and every site and old download link would break.
- **Archive the release homes as soon as everything has moved:** an archived repository takes no new release, so every installed copy would stop getting updates the day it's archived.

## Consequences

- Until the App exists, a moved plugin can only be released from its release home's own workflow, from the code there, so any fix has to be made in both places. That's a reason to set up the App before the next fix that can't wait.
- The first release of each plugin from here is also the pull request that retires its release home's workflows, so the switch happens one plugin at a time, in the order they get changes worth releasing.
- Until the archive, the organisation keeps about 70 repositories with no code in their `main`; after it, they're read-only. Either way their releases, sites and stars stay where users found them.
- Archiving needs a change to every plugin's update check and to the bundle, so it starts with one plugin, as the first release from here does.
