---
status: accepted (built)
---

# Setup steps in the window, and Ableton Live without a virtual port

A **Setup** button in the header shows, in place of the controls, how to play a synth from the plugin in Ableton Live, with a line for other hosts. The readouts stay above the steps, so they show whether a note is heard and sent while the player sets up the tracks.

Live takes the plugin's MIDI directly: the VST3 goes on the guitar's audio track, and a MIDI track picks it under **MIDI From**. The README and the website said Live couldn't, and sent its users to the standalone app and a virtual MIDI port. The app isn't in the releases, so they had to build it.

This rests on Live's documented routing for plugins that send MIDI, and on users of another guitar-to-MIDI VST3 who run it this way. It hasn't been tried in Live with this plugin, nor has its pitch bend.

## Considered Options

- **A virtual MIDI port opened by the plugin:** Windows has none without another driver, it takes a thread to send from, and users of the other plugin found a port slower than the direct route.
- **The steps in the README only:** the player is stuck in the host, where the README isn't.
- **Showing the steps when the plugin first opens:** they'd be in the way in hosts and projects already set up.

## Consequences

- The steps name Live's own controls, so a Live version that renames them makes the steps wrong.
- The view isn't saved: the window opens on the controls.
- `the_setup_steps_fit_and_lead_back_to_the_controls` in `src/editor.rs` holds the layout and the way back.
