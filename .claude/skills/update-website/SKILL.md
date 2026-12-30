---
name: update-website
description: Bring one plugin's website, plugins/<repo>/site/, up to date with its latest release and open a pull request. Use after a plugin's release, or when the user asks to update, refresh or check a plugin's website.
---

# Update a plugin's website for a release

A plugin's site describes the plugin and links to the downloads of its latest release. `site/download.js` finds that release's files when the page loads, so links to files the release still has need no change. A site that links to `patch-notes.html` gets that page made from its releases when it is published (ADR 0021), so never write one. What goes stale is written by hand: formats, platforms, features, install steps, download cards and the screenshot.

`<repo>` below is the plugin's directory in `plugins/`, such as `open-lofi`. If the user named no plugin, take the one just released, or ask. For several plugins, do steps 1 to 3 for each and open one pull request.

## 1. List what changed for a visitor

The release is in the plugin's own repository, tagged `vX.Y.Z`. The source is here, tagged `<repo>/vX.Y.Z`. A plugin listed as `here` or `archived` in `RELEASED`, in `scripts/update_files.py`, has its new releases here: use `-R hamelatoire-plugins/open-plugins` and the tag `<repo>/vX.Y.Z`. Use the newest release unless the user names one.

```sh
gh release list -R hamelatoire-plugins/<repo> -L 2
gh release view <vX.Y.Z> -R hamelatoire-plugins/<repo> --json tagName,body,assets
git fetch --tags origin
git log --oneline <repo>/<previous>..<repo>/<vX.Y.Z> -- plugins/<repo>
git diff --stat <repo>/<previous>..<repo>/<vX.Y.Z> -- plugins/<repo>
```

If the release has no tag here, it was built from the plugin's own repository: read its history there with `gh`.

In `plugins/<repo>/`, account for each of these, changed or not:

- **Release files:** the `assets` list against the previous release's.
- **Formats and platforms:** the `assets` list and `au/`.
- **Features, modes, ranges and presets:** the parameters in `src/lib.rs`, `src/presets.rs`, and the feature list in `README.md`.
- **Install folders and steps:** `README.md` and `installer/`.
- **The screenshot:** the one `README.md` shows from `docs/screenshots/`.

If nothing a visitor would see changed (only fixes, CI or docs), say so and stop, with no pull request.

## 2. Check every part of the page against the release

Read `site/index.html` in full. Each of these must hold for the release, not for unreleased work on `main`:

- **The header, the meta and og descriptions and the tag list:** formats and platforms.
- **"What it does":** features, modes and the ranges of the settings.
- **"Formats":** one card per format, with the hosts that need it.
- **"Download":** one link per release file, whose name matches a real asset exactly. `data-asset="<file name>"` is for names without a version; `data-asset-pattern="<regex>"` with `data-fallback` is for names with one, such as the Windows installer. Each link's `<span>` says what's in the file.
- **"Installing the plugins":** the folder for each format and system, and the quarantine step for macOS bundles.
- **The screenshot:** change which file the page uses only if the README changed its own. `scripts/publish_site.py` copies `docs/screenshots/` to `screenshots/` when it publishes, so that path is missing locally. `scripts/publish_site.py preview <repo> <new folder>` writes the whole site as it will be published.

**After a first release**, a page may still be written as unreleased, with `download.js` switching it. Make it say so by itself: remove what's marked `data-unreleased`, and the `data-released hidden` from the rest, and take "in development" out of the title and descriptions.

## 3. Edit and look at it

- Edit only `plugins/<repo>/site/`. It is plain HTML: match the page's structure and wording. Its look is `website/look.css`, shared by every site (ADR 0023).
- Write the site with `scripts/publish_site.py preview <repo> <new folder>`, since `site/index.html` has no style on its own, and open its `index.html` in a browser at desktop and mobile widths. Check every changed link, and that `download.js` shows or hides each one correctly for this release.
- Take screenshots of the changed sections.

## 4. Open the pull request

- Branch from `main` and follow the root `AGENTS.md` for commits. Title: "Update <plugin>'s website for <vX.Y.Z>".
- In the description, list each change with the release fact it comes from, and add the screenshots.
- Leave release labels off: the site isn't part of a release.
- Once merged, `.github/workflows/pages.yml` starts the hub's build, which publishes every site in `HUB_SITES` (`scripts/publish_site.py`, ADR 0016). Check that the hub's run passed: `gh run list -R hamelatoire-plugins/hamelatoire-plugins.github.io -w Pages -L 1`. A `<repo>` not on that list isn't published there.
