# Creating a plugin

What a new plugin needs, beyond what the [coding standards](coding-standards.md) ask of every plugin. These were the family rules of Open Plugins Bundle (its ADR 0006), kept where they still apply to a plugin that lives here.

## In the pull request that creates it

1. **Start from the plugin closest to it** and copy its folder to `plugins/open-<name>/`, without its `src/`, `docs/`, `site/` and `packaging.toml`. The workspace picks the folder up by itself.
2. **Take fresh identities.** `packaging/identities.json` lists every one in use:
   - `CLAP_ID`: `com.hamelatoire.<name>`;
   - `VST3_CLASS_ID`: 16 bytes, starting with `Hamelatoire`;
   - with packages, in its `packaging.toml` ([ADR 0015](adr/0015-one-set-of-packaging-scripts.md)): a four-character AU subtype and a new GUID for `windows_app_id`, never those of the plugin you copied.

   Then run `scripts/identities.py --record`, which adds them to the file and fails if another plugin has one ([ADR 0010](adr/0010-saved-identities-and-the-registry.md)).
3. **Build every format:** VST3, CLAP and a standalone, on Windows, macOS (universal) and Linux.
4. **Name the bundle** in the root `bundler.toml`, and add the plugin to `LINTED_PLUGINS` in `scripts/lint.py`.
5. **Write its documents:** an `AGENTS.md` with its `CLAUDE.md`, a `README.md` with a section on building it, a copy of `COPYING`, and an ADR for each decision of its own. The stack, the licence and the release are the root's ADRs: don't repeat them.

## Its window

Build it from `crates/look` ([ADR 0018](adr/0018-one-look-for-every-window.md)), which draws what the family's windows have in common. You choose the accent, the layout and the graphs. Each item's doc comment says how to call it.

| For | Use |
|---|---|
| The colours | `Theme::new(<accent>)` in a `const THEME`, and `THEME.apply(&ctx)` once in `build` |
| The header | `header`, with `title`, `together` for controls that stay on one row, and `at_right` |
| A box of controls | `panel` and `panel_title`, or `section` over a row of switches |
| A continuous value | `Knob`, several in a `knob_row`, or `drag_field` where a knob doesn't fit |
| An enum | `choices`, or `choice` for each where the names or widths differ from the parameter's |
| On or off | `toggle`, or `on_off` beside or under a name |
| A whole number, such as a note | `stepper` |
| A file | `FileRow`, with `crates/file-picker` for its dialog |
| Levels | `InOutPeaks` from the audio thread to `InOutMeters`, or `Peak` and `Falling` for one of your own; `in_out_meters`, `level_meter`, `level_bar`, `duck_meter`, `mix_bar` |
| A graph's axes and grid | `Plot` with two `Axis`es, `y_lines` and `hz_lines` |
| What's in a graph | `Plot::curve` for a response, `fill_to` under it, `trace` for a value over time, `waveform` for peaks, `legend` for their names |
| A control you draw yourself | `turn_with_drag` and `turn_with_keys` to turn it, `focus_outline`, and a `widget_info` with its name |

A frequency response, on a graph 34 points in from the left and 20 up from the bottom for its labels:

```rust
let plot = Plot::new(area, Axis::log(20.0, 20_000.0), Axis::linear(-48.0, 12.0));
plot.y_lines(&painter, &THEME, [-36.0, -24.0, -12.0, 0.0], Some(0.0), |db| format!("{db:.0}"));
plot.hz_lines(&painter, &THEME, HzLabels::Every);
let points = plot.curve(240, |hz| filter.magnitude_db(sample_rate, hz));
fill_to(&painter, &points, plot.rect.bottom(), THEME.accent.gamma_multiply(0.12));
painter.add(Shape::line(points, Stroke::new(2.0, THEME.accent)));
```

- **Draw from the engine's own functions,** as above, so the graph can't drift from the sound ([coding standards](coding-standards.md#editor)).
- **Copy a test** named `every_control_is_reached_from_the_keyboard_at_the_smallest_size`. It draws the window at its smallest size, fails if texts overlap or run off it, and checks that Tab reaches every control by name. `LOOK_PICTURES=<folder>` makes it save pictures too.
- **A part you'd copy from another window** goes into `crates/look`, in a pull request that uses it in both.

Two windows to read: Open Bass DI Preamp, with a header, meters, two graphs and rows of knobs, and Open IR Loader, with a file, a waveform and a response.

## Before and at its first release

1. **No release home:** it's released here only ([ADR 0020](adr/0020-publishing-releases-here.md), step 7). List it as `here` in `RELEASED`, in `scripts/update_files.py`, before its release label: a plugin that isn't listed is published in a release home.
2. **Its website,** `site/` with a `style.css` that sets its window's accent, links to it and to the shared `look.css` ([ADR 0023](adr/0023-one-look-for-every-website.md)), a `download.js` and a download section that stays hidden until there's a release (copy Open Rotary Speaker's), a header link to `patch-notes.html`, which is made when the site is published ([ADR 0021](adr/0021-a-patch-notes-page-for-every-plugin.md)), and its screenshots in `docs/screenshots/`. It goes live once the plugin is in `HUB_SITES` in `scripts/publish_site.py` ([ADR 0016](adr/0016-serving-the-websites-from-the-hub.md)). Its address can never change after that ([ADR 0011](adr/0011-website-addresses-stay-and-the-bundle-moves-in.md)), so settle its name first.
3. **Its card on the hub,** in `hub/index.html`. Before the release it says "Coming soon" and has a "Follow on GitHub" button, as Open Convolution Reverb's does, for `scripts/hub_cards.py` to switch.
4. **Its row in `bundle/plugins.json`,** and in the table in `bundle/README.md`. Its first release then starts a bundle that includes it.
