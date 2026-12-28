# Creating a plugin

What a new plugin needs, beyond what the [coding standards](coding-standards.md) ask of every plugin. These were the family rules of Open Plugins Bundle (its ADR 0006), kept where they still apply to a plugin that lives here.

## In the pull request that creates it

1. **Start from the plugin closest to it** and copy its folder to `plugins/open-<name>/`, without its `src/`, `docs/`, `site/` and `packaging.toml`. The workspace picks the folder up by itself.
2. **Take fresh identities.** `packaging/identities.json` lists every one in use:
   - `CLAP_ID`: `com.hamelatoire.<name>`;
   - `VST3_CLASS_ID`: 16 bytes, starting with `Hamelatoire`;
   - with packages, in its `packaging.toml` ([ADR 0015](adr/0015-one-set-of-packaging-scripts.md)): a four-character AU subtype and a new GUID for `windows_app_id`, never those of the plugin you copied.

   Then run `scripts/identities.py --record`, which adds them to the file and fails if another plugin has one ([ADR 0010](adr/0010-saved-identities-and-the-registry.md)).
3. **Build every format:** VST3, CLAP and a standalone, on Windows, macOS (universal) and Linux.
4. **Name the bundle** in the root `bundler.toml`, and add the plugin to `LINTED_PLUGINS` in `scripts/lint.py`.
5. **Write its documents:** an `AGENTS.md` with its `CLAUDE.md`, a `README.md` with a section on building it, a copy of `COPYING`, and an ADR for each decision of its own. The stack, the licence and the release are the root's ADRs: don't repeat them.

## Before and at its first release

1. **No release home:** it's released here only, once the bundle reads the new address ([ADR 0020](adr/0020-publishing-releases-here.md), step 7).
2. **Its website,** `site/` with a `download.js` and a header link to `patch-notes.html`, which is made when the site is published ([ADR 0021](adr/0021-a-patch-notes-page-for-every-plugin.md)), and its screenshots in `docs/screenshots/`. It goes live once the plugin is in `HUB_SITES` in `scripts/publish_site.py` ([ADR 0016](adr/0016-serving-the-websites-from-the-hub.md)).
3. **Its card on the hub,** by a pull request to `hamelatoire-plugins/hamelatoire-plugins.github.io`.
4. **Its row in the bundle's `plugins.json`,** by a pull request to `hamelatoire-plugins/open-plugins-bundle`. The bundle's next daily run then includes it.
