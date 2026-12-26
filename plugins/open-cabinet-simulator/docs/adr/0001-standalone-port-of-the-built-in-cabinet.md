---
status: accepted
---

# A standalone port of the pedalboard's built-in cabinet

The built-in cabinet (Open Bass Pedalboard, ADR 0040) is ported as its own plugin. `src/cabinet.rs`
is copied unchanged from the pedalboard, so a fix goes there too, and its filters are
`crates/pedal-blocks`, which both use. The design values
are the ADR's and are unverified against a measured cabinet. The plugin uses the pedalboard's
conventions: no allocation or locks in `process`, zero latency, and a bit-exact bypass when off.
The GitHub repository and the editor, presets and installers are not built yet.
