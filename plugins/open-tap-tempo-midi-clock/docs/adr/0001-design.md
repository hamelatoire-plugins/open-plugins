---
status: accepted (built)
---

# Tap a tempo and send it as MIDI clock

A drum machine or a synth with a sequencer often needs a tempo that a player taps in by hand. This plugin counts the taps and sends MIDI clock: 24 ticks per quarter note, with Start and Stop, so that devices follow it.

## What each format can send

Checked in December 2026 against the CLAP and VST3 headers and the pinned nice-plug (root ADR 0001).

| Format | Clock | How |
| --- | --- | --- |
| Standalone | Yes | nice-plug's `MidiSysEx` event may hold any MIDI bytes, and the standalone sends them to its MIDI port as they are |
| CLAP | Yes, if the host passes it on | As CLAP's raw MIDI event, `CLAP_EVENT_MIDI`, which holds any MIDI message |
| VST3 | **No** | VST3 has messages for Start, Continue and Stop (`ivstmidicontrollers.h`), but none for a clock tick. Its data event is for SysEx only |

- **In VST3 the plugin sends nothing.** Start and Stop without ticks would start a device at a tempo of its own. It says so in the README rather than pretending.
- **In CLAP, `clock_event` makes the raw event from a controller event.** nice-plug would send a `MidiSysEx` event as `CLAP_EVENT_MIDI_SYSEX`, which a clock message isn't. It makes the first byte of a controller as `0xb0 | channel`, and the first byte of every clock message already contains `0xb0`, so passing that byte as the channel gives exactly the clock's bytes. It depends on how nice-plug builds the event: `clap_events_hold_the_clocks_own_bytes` fails if that changes. An event for raw MIDI in nice-plug would replace it.
- **Whether the CLAP clock leaves the host is up to the host.** Many keep MIDI clock for themselves. It hasn't been tried in one yet.

## Decisions

- **Source** chooses the tempo. **Tap** (the default) uses the taps, or the Tempo control. **Host** uses the host's tempo and song position.
- **The clock runs while the host plays**, in both. The standalone always plays, so it starts at once. **Bypass** stops it. There is no separate run control.
- **A tap** is any MIDI note-on, or the Tap control turning on. Both are timed to the sample. The standalone has no window, so a pad or a key is the only way to tap there.
- **The tapped tempo** is the mean of the last 4 intervals (`src/tap.rs`). A gap over 2.5 s starts a new count, a tap within 0.1 s of the last is part of it (a bouncing pad), and tempos outside 30 to 300 BPM are ignored.
- **The newest wins:** a tap replaces the Tempo control, and moving the control replaces the taps. The tapped tempo is saved with the project, under the persist key `tapped`, because a plugin can't move its own control from the audio thread.
- **Ticks fall on the first sample at or after their place** (`src/clock.rs`), counted in ticks and not in samples, so they stay even across blocks and tempo changes. A new tempo starts on the sample of the tap that made it. It doesn't move the ticks to the beat of the taps, which would make them uneven.
- **Following the host, a start inside the song** sends the song position, then Continue on the next sixteenth, since MIDI can only point at sixteenths. A loop or a jump sends Stop and starts again the same way. With taps there is no song, so the clock runs on through a loop.
- **Start and the first tick are on the same sample**, in that order, so the first tick is the beat.
- **The sound passes through** unchanged.

## Considered Options

- **Sending the clock as SysEx in CLAP and VST3:** less code, but mislabelled in both, so a host may drop it or, worse, record it as SysEx.
- **Sending Start and Stop alone in VST3:** see above.
- **Notes or controllers as a stand-in for the clock:** works in any host, but it isn't MIDI clock, and nothing would follow it without being set up to.
- **Setting the host's tempo from the taps:** neither CLAP nor VST3 lets a plugin do it.
- **A virtual MIDI port opened by the plugin itself:** would give VST3 a clock. It needs a MIDI library, a thread of its own and a way to choose the port, on every system. Worth it only if the VST3 matters to someone.

## Consequences

- **The standalone's ticks are only as even as its audio blocks.** nice-plug sends a block's MIDI as soon as the block is made, so a tick can be early or late by up to a block: 11 ms at the default 512 samples, 1.3 ms at `--period-size 64`, which the README recommends. The average tempo is exact. JACK keeps the exact sample.
- Closing the standalone can't send a Stop: turn the device off by hand.
- The plugin asks never to be put to sleep, because the clock has to go on in silence and the taps are timed by it.
- `src/tests.rs` runs the whole plugin on a simulated host, and checks the sample of every message.
- Latency: none.
