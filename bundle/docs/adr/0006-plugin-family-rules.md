---
status: accepted
---

# The rules every plugin in the family follows

**In open-plugins,** where every plugin now lives, these rules are replaced by the root `AGENTS.md`, `docs/coding-standards.md` and `docs/new-plugin.md` (open-plugins ADR 0011). What follows is how it was when each plugin had its own repository.

The plugins share one stack and one repository layout, so CI, releases, installers, the website and this bundle work the same way for all of them. A new plugin starts as a copy of the newest sibling minus `src/` and `docs/`, and keeps these rules:

- **Stack:** Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug), pinned to the same git commit as the siblings, and nice-plug-egui with `egui` 0.37 as a direct dependency. The editor is a `NiceEguiApp` with `EguiEditorState` on the plugin. VST3 and CLAP for Windows, macOS (universal) and Linux, plus a standalone, built with `cargo xtask bundle`.
- **Licence:** GPL-3.0-or-later, and only GPL-compatible dependencies.
- **Repository:** `hamelatoire-plugins/open-<name>`, public, with `xtask`, `.github/workflows/build.yml` and `pages.yml`, `.github/set_version.py`, `installer/windows/` (Inno Setup, fresh `AppId`), `au/` (clap-wrapper Audio Unit), `site/` (`index.html`, `download.js`, `style.css`) and `.claude/skills/update-website`.
- **Documentation:** `docs/adr/` starting with the stack and the licence, then the plugin's own decisions, then public repository, release label, installer and Audio Unit. `AGENTS.md` (with `CLAUDE.md` holding `@AGENTS.md`), a README with a Building section, unit tests, and screenshots in `docs/screenshots/`.
- **GitHub settings:** labels `release:patch`, `release:minor` and `release:major`; the "Protect main" ruleset (pull request required, no force push or deletion) requiring `Build windows`, `Build linux` and `Build macos-universal`; auto-merge allowed; Pages built by the workflow. Copy the labels and the ruleset from the newest sibling with `gh api`.
- **Commits** use the GitHub noreply address. No personal email, local paths or credentials in a public repository.
- **Website:** each plugin gets a card on the hub, `hamelatoire-plugins/hamelatoire-plugins.github.io`, added through a pull request. An unreleased plugin gets the "Coming soon" badge and a "Follow on GitHub" button.
- **Bundle:** each new plugin is added to `plugins.json` here when it's created; it joins the installer with its first release. Every released plugin belongs in the bundle, with no exceptions (the owner's decision, 31 December 2026), and the daily run opens an issue for one that's missing (ADR 0011).

## Consequences

- A rule changed for one plugin should change for all of them, or be recorded as an exception in that plugin's ADRs.
- Release assets must keep the shape the bundle reads ([ADR 0007](0007-release-assets-are-a-contract.md)), and saved identities must stay unique across the family ([ADR 0008](0008-identity-registry.md)).
