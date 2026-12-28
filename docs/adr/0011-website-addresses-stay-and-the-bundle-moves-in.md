---
status: proposed
---

# Website addresses don't change, and the bundle moves in

## Website addresses don't change

Every address a user, a search engine or another site has for the family keeps working, and serves the same page:

- each plugin's website, `https://hamelatoire-plugins.github.io/<repo>/` (for example `/open-bass-pedalboard/`);
- the hub, `https://hamelatoire-plugins.github.io/`, and its card for each plugin;
- each plugin's and the bundle's GitHub releases page and `releases/latest/download/...` links ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)).

A plugin's site source moves here with the plugin, to `plugins/<repo>/site/`, and the hub serves it at the same address ([ADR 0016](0016-serving-the-websites-from-the-hub.md)). At first the plugin's repository went on serving it, from a `gh-pages` branch ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)). No site moves under this repository's own Pages address (`/open-plugins/<repo>/`), and no address is replaced by a redirect. The same goes for every way of serving the sites that comes later: whatever does it has to keep these addresses.

## The bundle moves in

`open-plugins-bundle` moves here, to `bundle/`, with its history ([ADR 0006](0006-moving-a-plugin-in-with-its-history.md), with `bundle/` in place of `plugins/<repo>/`): `plugins.json`, `installer/`, its own `docs/adr/` with their numbers, and its workflows merged into this repository's.

- **It still ships only released plugins.** It downloads each plugin's release assets from its release home, as Open Plugins Bundle ADR 0001 and 0007 say. Building it from this repository's sources would let it ship code no plugin released on its own.
- **Its repository becomes a release home too.** The bundle's releases keep being published to `hamelatoire-plugins/open-plugins-bundle`, tagged `vX.Y.Z`, with the same asset names and `manifest.json`. Here its tags are `open-plugins-bundle/vX.Y.Z` ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)).
- **The daily release and the release bot run here** (Open Plugins Bundle ADR 0004 and 0011). They compare against the `manifest.json` on the bundle's latest release in its release home, as now.
- **The family rules and the identity registry move here,** and did before the bundle, on 27 December 2026. The rules in Open Plugins Bundle ADR 0006 that weren't already here are in [Creating a plugin](../new-plugin.md). The registry in its ADR 0008 is `packaging/identities.json`, checked against every plugin ([ADR 0010](0010-saved-identities-and-the-registry.md)).
- **Its saved identities don't change:** the installer `AppId`, the macOS package identifiers `com.hamelatoire.bundle.<repo>.<format>` and the Linux package name `open-plugins-bundle`.

## Considered Options

- **Serve every site from this repository's Pages:** one deploy, but each address would become `/open-plugins/<repo>/`, and GitHub Pages can't redirect the old ones.
- **Move the sites into the hub repository**, which can serve `/<repo>/` once a plugin repository turns its own Pages off: the addresses stay, but the hub then deploys 70 sites, and a broken hub build takes every plugin's site down with it. Turned down here, then chosen in [ADR 0016](0016-serving-the-websites-from-the-hub.md), which checks each build before it's deployed.
- **Keep the bundle in its own repository** (what ADR 0010 left open): it works, but the family rules and the registry would live apart from the plugins they govern, and the bundle's workflows would be the one place still to change by hand.
- **Build the bundle from this repository's sources:** one build for everything, but the bundle could then ship a version no plugin released, which Open Plugins Bundle ADR 0001 rules out.

## Consequences

- Moving a plugin, or the bundle, changes no address anyone has.
- The bundle's move comes once the release job publishes to release homes: it needs the same GitHub App ([ADR 0007](0007-the-plugin-repositories-stay-as-release-homes.md)).
- **It moves in two steps.** First its source and history, with its workflows left in `bundle/.github/`, where GitHub doesn't run them. Then the switch: its workflows are turned off in its own repository before they run here, so two copies never publish. Until the switch, the bundle is released from its own repository, and a change is made in both places.
- `bundle/` holds no Rust. Its move adds `bundle/` to the files `scripts/affected.py` ignores, with a test, so a bundle change doesn't build every plugin; after the switch, the bundle's own jobs run for changes under `bundle/` instead.
- `AGENTS.md`, `docs/coding-standards.md` and `docs/new-plugin.md` here replace the "Rules for the plugin family" in the bundle's `AGENTS.md`.
