---
status: accepted (built)
---

# A release bot catches plugins that aren't in the bundle or on the hub yet

**In open-plugins,** where the bundle now lives, the bundle's half is a job of the daily run. It opens the issue with the workflow's own token, so it needs no App, and Claude no longer drafts the row (open-plugins ADR 0011). The hub's half is unchanged.

The daily run (ADR 0004) already ships a listed plugin's new version, and the hub's cards link to each plugin's own site, so a plugin's later releases need no change here or on the hub. A plugin's first release is different. If it isn't in `plugins.json`, the bundle doesn't install it, and its hub card still says "Coming soon" until someone remembers to change it.

A GitHub App, the release bot, runs a workflow every hour in this repository and in the hub:

- **Here** (`.github/workflows/release-bot.yml`, `installer/find_new_plugins.py`): a released plugin that isn't in `plugins.json` gets an issue. If `CLAUDE_CODE_OAUTH_TOKEN` is set, Claude also drafts the row and the README table in a pull request that waits for review, because the display name and description are a judgement call. A plugin with no row in the identity registry (ADR 0008) is only reported: the registry comes first.
- **On the hub** (`scripts/sync_releases.py`): a "Coming soon" card whose plugin has a release and a live site is switched to Download in a pull request that merges by itself. A released plugin with no card gets an issue, and a draft card from Claude when the token is set.

This repository is skipped by name, and on the hub so is `open-lofi`. The bundle skipped it too, as a private plugin, until the owner decided on 31 December 2026 that every released plugin belongs in the bundle (ADR 0006). Both bots take the released plugins from open-plugins' `releases.json` (open-plugins ADR 0020), so one with an archived repository, or none, is still seen.

The bot uses an App token, not the workflow's own: pull requests opened with `GITHUB_TOKEN` don't start other workflows, so `Build windows` would never run and nothing would merge. Its secrets are the organization's `RELEASE_BOT_APP_ID` and `RELEASE_BOT_PRIVATE_KEY`. Both workflows also accept a `plugin-released` `repository_dispatch`, so a plugin's release job can trigger them at once later. The hourly run doesn't depend on that.

## Considered Options

- **Each plugin's release dispatches to the bundle and the hub:** faster, but it means changing every plugin's `build.yml` and giving each one the App's key. The hourly check gets the same result within the hour with no change to the plugins.
- **Let the bot add new plugins with no review:** the row and the card need a name, a description and a category, which a script would guess.
- **Keep doing it by hand** with the `update-bundle` and `update-hub` skills: plugins went unlisted until someone remembered.
