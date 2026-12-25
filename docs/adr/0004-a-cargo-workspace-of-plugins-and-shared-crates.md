---
status: accepted (built)
---

# A Cargo workspace of plugins and shared crates

```
Cargo.toml              the workspace: members, [workspace.dependencies], profiles
Cargo.lock              one for every plugin
xtask/                  one `cargo xtask bundle`, for any plugin or several
plugins/<repo>/         one plugin, named after its repository (plugins/open-chorus)
  Cargo.toml  src/  docs/adr/  docs/screenshots/  site/  installer/  au/  AGENTS.md  README.md
crates/<name>/          shared code (ADR 0005)
docs/adr/               decisions about the repository as a whole
.github/workflows/      one build.yml and one pages job for every plugin
```

A plugin's directory is its old repository minus what the workspace now holds once: `xtask/`, `.github/`, `.github/set_version.py`, `Cargo.lock`, the release profile and the `update-website` skill (`.claude/skills/`). Everything else stays with the plugin, including its own `docs/adr/` with its old numbers, its `AGENTS.md` and its `README.md`. Claude Code and other agents read the root `AGENTS.md` and the plugin's own when working in `plugins/<repo>/`.

The crate names don't change (`bass_pedalboard`, `chorus`, …), so `cargo xtask bundle bass-pedalboard --release` works as before and writes to the shared `target/bundled/`.

## Considered Options

- **Group plugins by kind** (`plugins/dynamics/open-compressor`): one more level for every path, and some plugins belong to two kinds.
- **Drop the `open-` prefix** (`plugins/chorus`): shorter, but the directory would no longer match the repository, the release tag ([ADR 0008](0008-per-plugin-releases-from-one-repository.md)), the bundle's `plugins.json` or the macOS package identifiers.

## Consequences

- A plugin's ADR numbers stay as they are, so links in old pull requests and commit messages still make sense. Root ADRs are numbered on their own.
- Plugin-only commands take `-p <crate>`: `cargo test -p bass_pedalboard --lib`.
- One shared `target/` builds nice-plug, egui and the shared crates once for every plugin on a machine.
- The release profile (LTO, codegen units) is one setting for every plugin. A plugin that needs another uses a named profile.
