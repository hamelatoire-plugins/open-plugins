---
status: accepted (built)
---

# A daily run releases the bundle when a plugin has a new release

A bundle that lags behind the plugins sends people to old versions. Once a day (and on a manual run), CI reads the latest release tag of every plugin into a manifest such as `{"open-guitar-tuner": "v0.3.0", ...}` and compares it with the `manifest.json` attached to the latest bundle release. If they differ, it builds and publishes the next patch version. The build downloads exactly the tags in the manifest, and the release notes list them, so the notes always match the installer. If they match, the daily run stops there and builds nothing. If no plugin's release can be read at all, the run fails instead.

## Considered Options

- **Each plugin's release triggers the bundle** with `repository_dispatch`: immediate, but every plugin repository would need a token with write access here.
- **Only release by hand:** easy to forget.
- **Build every day even when nothing changed:** it publishes nothing, and a broken build still shows in the next pull request or release.

## Consequences

- A plugin release reaches the bundle within a day.
- `manifest.json` is attached to every release. Don't remove it: the next run compares against it, and without it every daily run releases again.
- GitHub turns off scheduled workflows after 60 days without activity in a repository. If that happens, re-enable the workflow from the Actions tab.
