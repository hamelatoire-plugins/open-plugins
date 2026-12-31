# Open SoundFont Player

A MIDI instrument for user-provided SoundFont 2 (`.sf2`) banks. Choose a bank, pick one of its presets and play it from MIDI. The bank path and selected preset are saved with the project; the bank itself stays on disk and is never bundled with the plugin.

![Open SoundFont Player's window: the loaded bank's name, its instruments in a list with Electric Piano selected and a filter above, Reverb, Chorus and Level knobs, and a line on what MIDI does](docs/screenshots/plugin.png)

The Reverb and Chorus knobs add to the amounts the bank sets for itself. Drum kits (bank 128) play on MIDI channel 10, and other instruments on the rest.

The first implementation supports the bank's key and velocity zones, samples, tuning, loops, filters, envelopes and MIDI controllers through RustySynth. The bank's reverb and chorus are handled by RustySynth and mixed into the stereo output. Global attack, decay, sustain and release controls and separate reverb and chorus outputs are not implemented yet; see [root ADR 0024](../../docs/adr/0024-soundfont-player.md).

The update check is off by default. Turn on **Check for updates** in the **Updates** menu, and at most once a day the plugin asks GitHub for the latest release, sending your IP address and the plugin's version. It only links to the release page.

## Build

```sh
cargo build -p soundfont_player
cargo xtask bundle -p soundfont_player --release
cargo run --release --bin soundfont-player-standalone
```

The plugin builds as VST3 and CLAP, with a standalone for trying a bank outside a host. SoundFonts are not included; use a bank whose licence permits your intended use.

## Source map

- `src/loader.rs` reads the bank and prepares the synthesizer away from the audio thread. Restored banks load during activation; banks chosen in the editor load in the background.
- `src/lib.rs` applies MIDI events at their sample positions and renders the stereo output.
- `src/editor.rs` is the window: the bank, its presets, the effects and the level.
