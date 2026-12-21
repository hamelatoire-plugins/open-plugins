---
status: accepted (built)
---

# GPL-3.0-or-later

The repository is GPL-3.0-or-later, like every plugin in it: `COPYING` at the root covers the whole tree. A new dependency, in a plugin or a shared crate, needs a GPL-compatible licence. Notices that a plugin keeps for code it follows (NAM Core's MIT notice in Open NAM Player and Open Bass Pedalboard) stay in that plugin's README, and move to the shared crate's README with the code ([ADR 0005](0005-shared-crates-instead-of-copied-files.md)).

## Consequences

- A plugin moved in keeps its licence. None is under anything else today.
