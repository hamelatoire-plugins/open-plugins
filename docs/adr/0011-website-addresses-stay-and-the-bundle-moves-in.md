---
status: proposed
---

# Website addresses don't change, and the bundle moves in

## Website addresses don't change

Every address a user, a search engine or another site has for the family keeps working, and serves the same page:

- each plugin's website, `https://hamelatoire-plugins.github.io/<repo>/` (for example `/open-bass-pedalboard/`);
- the hub, `https://hamelatoire-plugins.github.io/`, and its card for each plugin;
- each plugin's GitHub releases page and `releases/latest/download/...` links ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)).

A plugin's site source moves here with the plugin, to `plugins/<repo>/site/`, and the hub serves it at the same address ([ADR 0016](0016-serving-the-websites-from-the-hub.md)). At first the plugin's repository went on serving it, from a `gh-pages` branch ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)). No site moves under this repository's own Pages address (`/open-plugins/<repo>/`), and no address is replaced by a redirect. The same goes for every way of serving the sites that comes later: whatever does it has to keep these addresses.

## The bundle moves in

`open-plugins-bundle` moves here, to `bundle/`, with its history ([ADR 0006](0006-moving-a-plugin-in-with-its-history.md), with `bundle/` in place of `plugins/<repo>/`): `plugins.json`, `installer/`, its own `docs/adr/` with their numbers, and its workflows as one here, `bundle.yml`.

- **It still ships only released plugins.** It downloads each plugin's release assets from its release home, as Open Plugins Bundle ADR 0001 and 0007 say. Building it from this repository's sources would let it ship code no plugin released on its own.
- **Its releases are published here,** tagged `open-plugins-bundle/vX.Y.Z` ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)), with the same asset names and `manifest.json`, and marked as this repository's latest release, which no plugin's release is ([ADR 0020](0020-publishing-releases-here.md)). So `https://github.com/hamelatoire-plugins/open-plugins/releases/latest` is the newest bundle. The owner decided this on 29 December 2026. Before, its repository was to stay as a release home, which could never be archived.
- **Its old repository is then archived,** with no wait: the bundle has no update check, so no installed copy reads it. Its old releases stay there, and its README points here. Its `releases/latest` stays at the last bundle published there: the one address of the family that stops following new releases.
- **It's released here after every plugin release, and once a day,** by `bundle.yml` with `scripts/bundle_release.py` (Open Plugins Bundle ADR 0004). It compares against the `manifest.json` of the newest bundle here, or in the old repository until there is one here.
- **The release bot is a job of the daily run** (Open Plugins Bundle ADR 0011). It opens an issue for a released plugin the bundle lacks, with the workflow's own token. It no longer has Claude draft the row: that needed an App key and a token that were never set here.
- **The family rules and the identity registry move here,** and did before the bundle, on 27 December 2026. The rules in Open Plugins Bundle ADR 0006 that weren't already here are in [Creating a plugin](../new-plugin.md). The registry in its ADR 0008 is `packaging/identities.json`, checked against every plugin ([ADR 0010](0010-saved-identities-and-the-registry.md)).
- **Its saved identities don't change:** the installer `AppId`, the macOS package identifiers `com.hamelatoire.bundle.<repo>.<format>` and the Linux package name `open-plugins-bundle`.

## Considered Options

- **Serve every site from this repository's Pages:** one deploy, but each address would become `/open-plugins/<repo>/`, and GitHub Pages can't redirect the old ones.
- **Move the sites into the hub repository**, which can serve `/<repo>/` once a plugin repository turns its own Pages off: the addresses stay, but the hub then deploys 70 sites, and a broken hub build takes every plugin's site down with it. Turned down here, then chosen in [ADR 0016](0016-serving-the-websites-from-the-hub.md), which checks each build before it's deployed.
- **Keep the bundle in its own repository** (what ADR 0010 left open): it works, but the family rules and the registry would live apart from the plugins they govern, and the bundle's workflows would be the one place still to change by hand.
- **Build the bundle from this repository's sources:** one build for everything, but the bundle could then ship a version no plugin released, which Open Plugins Bundle ADR 0001 rules out.

## Consequences

- Moving a plugin changes no address anyone has. Moving the bundle leaves its old links working, but on its last release there.
- Publishing the bundle here needs no GitHub App: the workflow's own token can do it.
- **It moves in steps.** First its source and history. Then `bundle.yml`, which builds but releases nothing until the repository variable `BUNDLE_RELEASES_HERE` is `true`. To switch, the owner turns off the workflows in the old repository, then sets the variable, so two places never publish. Until then the bundle is released from its own repository, and a change is made in both places. After the first release here, the hub's buttons and `bundle/README.md` point to it, and the old repository is archived.
- `bundle/` holds no Rust. Its move adds `bundle/` to the files `scripts/affected.py` ignores, with a test, so a bundle change doesn't build every plugin; `bundle.yml` runs for changes under `bundle/` instead.
- `AGENTS.md`, `docs/coding-standards.md` and `docs/new-plugin.md` here replace the "Rules for the plugin family" in the bundle's `AGENTS.md`.
