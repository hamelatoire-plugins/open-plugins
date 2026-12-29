---
status: accepted
---

# An opt-in notice when a newer version is out

The check and the menu are now `crates/update-notice`, shared by every plugin that has them (the root ADR 0017). The menu was in the gain-reduction panel's corner until the presets had a row of their own.

Nothing told a user that a newer release existed. This ports the design of Open Bass Pedalboard's ADR 0051, which has the research.

## Decision

- **Off by default.** The user turns it on in the **Updates** menu after the preset menu, which says what is sent: the IP address and `User-Agent: OpenDeEsser/<version>`. The plugin made no network call before this.
- **At most once a day**, on a background thread started when the editor opens, with a 5-second timeout and a 64 KiB limit. Nothing runs on the audio thread. Every error is silent.
- **It reads `https://hamelatoire-plugins.github.io/open-plugins/open-de-esser/latest.json`**, and nothing else. It opens only that version's release page, in this repository or in the plugin's release home (the root ADR 0020). Copies up to v0.7.1 read `releases/latest/download/latest.json` from the release home, and fall back to the GitHub REST API when that file is missing.
- **It only links to the release page.** Nothing is downloaded or installed.
- The choice is global, in `open-de-esser/update.json` in the user's data folder, not in the session.
- The request uses `ureq` 3 (MIT OR Apache-2.0).

## Consequences

Most users won't turn it on. A sandboxed host without network access shows no notice.
