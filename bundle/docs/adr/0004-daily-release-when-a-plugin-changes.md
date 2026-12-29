---
status: accepted (built)
---

# A daily run releases the bundle when a plugin has a new release

**In open-plugins,** where the bundle now lives, `bundle.yml` does this with `scripts/bundle_release.py`, and the latest bundle is the newest `open-plugins-bundle/vX.Y.Z` release there (open-plugins ADR 0011). Every plugin release also starts it, once `updates.yml` has served the new `latest.json`, so the bundle follows a release as soon as it's built. The owner asked for that on 29 December 2026. The daily run stays, for a run that failed and for a release made in a plugin's own repository.

A bundle that lags behind the plugins sends people to old versions. Once a day (and on a manual run), CI reads the newest version of every plugin into a manifest such as `{"open-guitar-tuner": "v0.3.0", ...}` and compares it with the `manifest.json` attached to the latest bundle release. If they differ, it builds and publishes the next patch version. The builds download exactly the releases in the manifest and check each file's SHA-256, and the release notes list them, so the notes always match the installer. If they match, the daily run stops there and builds nothing. If a lookup fails, the run fails instead, so a network fault can't drop a plugin.

The versions, download addresses and checksums come from `https://hamelatoire-plugins.github.io/open-plugins/<repo>/latest.json` (`installer/find_releases.py`), and `releases.json` beside them says which plugins are released. They name the right release whether it's in the plugin's own repository or in open-plugins (open-plugins ADR 0020). The manifest keeps versions as `vX.Y.Z` in both cases: any other form would make every plugin look changed.

## Considered Options

- **Each plugin's release triggers the bundle** with `repository_dispatch`: immediate, but every plugin repository would need a token with write access here. In open-plugins, the workflow's own token is enough, so it does now.
- **Only release by hand:** easy to forget.
- **Build every day even when nothing changed:** it publishes nothing, and a broken build still shows in the next pull request or release.

## Consequences

- A plugin release from open-plugins starts a new bundle by itself, and any other reaches it within a day. Several releases close together can share one bundle, or get one each: a run takes every new version there is when it starts, and the next one releases only if there's more.
- `manifest.json` is attached to every release. Don't remove it: the next run compares against it, and without it every daily run releases again.
- GitHub turns off scheduled workflows after 60 days without activity in a repository. If that happens, re-enable the workflow from the Actions tab.
