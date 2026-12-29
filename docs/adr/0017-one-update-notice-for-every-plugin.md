---
status: accepted (built)
---

# One update notice for every plugin

The plugins that tell the user about a newer release, every released one with a window, all use `crates/update-notice`, the crate `update_notice`, for the check and for the menu that shows it. **A plugin passes its repository, name and version, and chooses where the menu goes. Everything else is the crate's.** The design is Open Bass Pedalboard's ADR 0051, which has the research on sources, privacy and HTTP crates. Only the address it reads has changed since.

Before this, 13 plugins each had a copy of `update_check.rs` and drew the menu themselves. The 13 checks had stayed the same but for names and comments. The menus had drifted: two kinds of button, "Update" in Open Delay where the others said "New version", Open Chorus's title in place of a button, five colours, and different widths. In six plugins the note on what is sent ran on in one line, and in Open Guitar Tuner it ran off the window.

- **The button** says **Updates**, or **New version** in one yellow when a newer release is out. The words change too, so it isn't colour alone. A screen reader hears it as "Update menu" with those words as its value.
- **The menu** holds "vX.Y.Z is out.", **Open release page**, **Skip this version** and **Dismiss** when there is a newer release, then **Check for updates** and the note on what is sent.
- **It goes after the preset menu.** Where there is no preset menu, or no room beside it at the smallest window, the plugin picks a fixed place: Open Gate the foot of the side panel, Open Auto Pitch the corner of the scale panel, Open Guitar Tuner the foot of the window, Open IR Loader the right of the header. The nine other plugins with no preset menu in their header have it at the header's right: Open Key Detector, Open Loudness Meter, Open NAM Player, Open Pad Sampler, Open Pitch to MIDI, Open Spectrum Analyzer, Open Step Sequencer, Open Stereo Scope and Open Wave Editor. A header too narrow for it goes on to a second row (ADR 0018).
- **It reads one address per plugin,** `https://hamelatoire-plugins.github.io/open-plugins/<repo>/latest.json`, and opens only that version's release page ([ADR 0020](0020-publishing-releases-here.md)). Copies released before that read `latest.json` from the plugin's release home (ADR 0007).
- **The saved file doesn't change.** The user's choice is in `<repo>/update.json` in the per-user data folder, which older copies read too. `Product::repo` names the address and the folder, so it is the plugin's directory here, and `scripts/test_update_notice.py` checks that it is.

## Considered Options

- **Keep the copies and correct them:** they would drift again.
- **Share the check and leave the menu to each plugin:** the check hadn't drifted. The menu had.
- **Each plugin's own accent for "New version":** it fits each window better, but the same message would look different from one plugin to the next.

## Consequences

- To fit the button at the smallest window, the headers of Open Auto Filter, Open Bitcrusher, Open Chorus and Open Delay are tighter, and Open Compressor's, Open Limiter's, Open Multiband Compressor's, Open Phaser's and Open Utility's lost their "PRESET" label. Open Limiter's latency in samples moved to its tooltip.
- Open Chorus's menu no longer names the version that is running.
- A change to the notice builds and tests every plugin that has it (ADR 0009), and reaches users with each plugin's next release.
- Moving the update address was one change here, in `Product` (ADR 0020).
- A plugin without the notice gets it with one dependency, one constant and three calls. The first 13 plugins had it already, and the 23 other released plugins with a window got it next.
