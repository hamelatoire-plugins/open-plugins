---
status: accepted
---

# One look for every window

The windows share one set of colours and one set of controls, from `crates/look`. **A plugin chooses its accent, its layout and its graphs. Everything else that two windows draw alike is the crate's.** Built first: the crate, Open Utility and Open Vibrato. The other windows follow, a group at a time.

## What the windows look like today

39 of the 74 plugins have a window, each drawn by its own `editor.rs` with a copy of the same controls. They already look like one family. What differs, as counted on 26 December 2026:

| | Most windows | The others |
|---|---|---|
| Background, panel, graph | (18, 22, 28), (27, 34, 43), (13, 17, 23) in 28 to 30 | Drift: Open Limiter, Open Loudness Meter, Open Pitch to MIDI, Open Wave Editor's panel. Tinted: Open Lo-fi, Open NAM Player, Open Reverb, Open Saturator, Open Tremolo. A board: Open Bass Pedalboard |
| Accent | the family's blue in 20 | 12 other accents in 15 windows. Open Limiter, Open Loudness Meter, Open Pitch to MIDI and Open Bass Pedalboard name none |
| Quiet text | grey 136 or a little lighter where contrast was checked | grey 80 to 90 in 14 windows, 2 to 2.7:1, where text needs 4.5:1 |
| Knob | 44 points, a ring open at the bottom, name and value under it. 200 points of drag is the whole range, Shift is five times finer, a double click resets | 48 points in Open Limiter. Name beside the knob in a few. Below its origin the ring is amber, blue or the accent |
| Turning a knob from the keyboard | 13 windows, the ones with an update notice | none in the other 26, whose controls also have no name for a screen reader and don't show the focus |
| A lit switch | light blue text on 60% of the accent, 2.9 to 3.5:1 on the accents measured | text in the accent on that fill in Open Utility, 2:1 |
| Title | capitals, 17 points | "Open Limiter" and "Open Loudness Meter" at 20 points |
| Preset menu | the same everywhere, from `crates/presets` | |
| Level meter | green, yellow from -6 dB, red over 0 dB | no yellow in some, such as Open Utility and Open Stereo Scope. Two greens, three reds, and a fall of 24 or 30 dB a second in most |
| Resizing | a corner to drag, and a smallest size of its own | Open Limiter, Open Loudness Meter, Open Pitch to MIDI and Open Guitar Tuner have a fixed size |

No plugin's ADRs give a reason for its colours. Two come close: Open Channel Strip's ADR 0009 says its window "keeps the family's single look", and Open Wave Editor's ADR 0014 explains its rows and painted icons. So the greys, the greens, the title sizes and the missing keyboard control are drift. An accent that tells a plugin apart, and a pedal drawn as a pedal, are choices.

## What is shared

- **Colours:** `Theme`. The backgrounds, text, grid, meter and warning colours are the same in every window. Every text colour reads at 4.5:1 on every background, and white reads on every lit switch, for every accent in use today. The crate's tests hold that.
- **Controls:** the knob, the number field, the switch, a row of choices, the title, a panel and its title, a meter's bar, the input, output, ducking and mix meters that eleven windows drew alike, the peaks on their way to them from the audio thread, and the row that loads a file.
- **Rows of controls:** an enum's choices, an ON/OFF pair, a stepper for a whole number, and knobs side by side.
- **What graphs are made of:** axes that turn a value into a place and back, the grid across and the frequency grid with their labels, a curve's points, a fill, a trace with gaps and colours, and a waveform in dB. A plugin still chooses its graph, its ranges and its colours. It draws its own curves on a shared `Plot`.
- **The focus:** the outline of a control the plugin draws itself.
- **The header's row:** `header` goes on to a second row when the window is too narrow, with related controls kept together. A plugin's test of its window fails if two texts overlap or one runs off the window.
- **Behaviour:** what most knobs do today, plus the keyboard control the 13 accessible windows have: Tab reaches a knob, the arrows turn it by 1%, Page Up and Down by 10%, Shift a tenth as far, and Delete resets it.
- **A click doesn't take the keyboard focus.** The host loses its space bar while anything in the window has it, so only Tab gives it.

## What a plugin chooses

- **Its accent,** and with a warm one, a cool colour for a knob below its origin.
- **Its layout,** window sizes, which graphs it shows and what's in them, and the colours that mean something in them, such as the left and right channels.
- **How fast its meters fall and their scale,** which suit what it measures.

## What only looks alike

Compared in December 2026, and left in the plugins:

- **Whole graphs:** transfer curves, sweeps, echoes and decays. They share the parts above and little else.
- **Meters with a scale beside them,** as in Open Limiter, Open NAM Player and Open Transient Shaper: each has its own range, colours and extra bars.
- **Value formatting:** the same number is "1k" on an axis, "1.0 kHz" in a reading and "1.00 kHz" on a knob, each for the room it has. Only the axis's is shared, inside `Plot::hz_lines`.
- **The big shift display** of Open Pitch Shifter and Open Formant Shifter: the same drag, in two different layouts. Their interval names are the same text, which isn't a window part.

These are the same in several windows, but wait for the pull requests that are changing those windows: a spectrum's curve and the finer frequency grid of the analyzers, a graph's title line, the host tempo in a header, and a round step for a time axis.

## Which stay different

- **Open Bass Pedalboard** keeps its board, its pedals and their colours, and takes the bright text grey and the code that turns a knob from the mouse or the keyboard. Its two dimmer greys stay lighter than the family's, which fall below 4.5:1 on its pedals and their buttons.
- **Open Wave Editor** keeps its small type and dense rows, **Open Guitar Tuner** its large note display, and **Open Step Sequencer** and **Open Pad Sampler** their grids. All four take the colours, switches and title.
- **The tinted five** take the shared backgrounds and keep their accents. Their tints had no recorded reason, and they are the most visible change here.

## How it rolls out

One group of similar plugins to a pull request, with before and after pictures. The windows with the least drift go first, then the tinted five, then the four with displays of their own. The 13 with the update notice wait for [ADR 0017](0017-one-update-notice-for-every-plugin.md) to land. Its notice then needs no change in the plugins: `Theme::apply` sets egui's own widgets, which its button and menu are made of, and its yellow for a new version can become `Theme::warn`.

Each plugin's test draws its whole window at its smallest size and checks that Tab reaches every control by name (`look::headless`). With `LOOK_PICTURES` set to a folder, it also writes the picture there. README and website screenshots are retaken in the pull request that visibly changes a window ([ADR 0023](0023-one-look-for-every-website.md)).

## Considered Options

- **Write the look down and leave the copies:** they'd drift again, as the 13 copies of the update check's menu did.
- **Put it in `crates/presets`:** Open Bass Pedalboard and the plugins without user presets need one and not the other.
- **Share the whole window, with its header and layout:** the headers hold different things, and a layout is what makes a plugin quick to use.
- **Share the modulation effects' LFO views:** compared, they mostly share only a name.
- **Share whole graphs, such as one response graph:** the filter, the comb and the impulse response differ in what they draw and what can be dragged, so it would be mostly options. Their axes and grids were the copied part.
- **One accent for all:** the accent is how you tell two open windows apart.

## Consequences

- A change to the look builds and tests every plugin that uses it (ADR 0009), and reaches users with each plugin's next release. Until all are released, a user sees both looks.
- Nothing saved changes: no parameter, ID, preset or window size (ADR 0010).
- A screen reader still hears nothing, because egui-baseview has no bridge to the system. The names are ready for one.
- The 35 plugins with no window can get one with much less code. Whether they should isn't decided here.
