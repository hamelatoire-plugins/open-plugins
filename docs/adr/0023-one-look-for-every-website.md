---
status: accepted
---

# One look for every website

Every plugin's website and the hub share one stylesheet, `website/look.css`, which follows the plugins' windows ([ADR 0018](0018-one-look-for-every-window.md)). A site's own `style.css` sets its accent and nothing else.

- **From the windows:** the background, panel and graph colours in `crates/look/src/theme.rs`, the font their text is drawn in, the title in capitals, and the knob in the header. The greys are lighter where a page's text needs it.
- **The accent is the window's.** A plugin with no window, and Open Bass Pedalboard, whose pedals each have a colour, take the family's blue. `test_every_site_has_the_shared_look_and_its_windows_accent` holds it.
- **A page asks for the look by linking to `look.css`,** as it does for its patch notes ([ADR 0021](0021-a-patch-notes-page-for-every-plugin.md)). `scripts/publish_site.py` then adds the files in `website/` to the site, and `scripts/hub_site.py` does the same for the hub's own page. The hub's `style.css` holds only what its cards need.
- **The font** is egui's Ubuntu Light, cut down to Latin letters and arrows, and served from here. Its licence asks for a changed copy to be renamed, so it's "Ubuntu Light derivative Hamelatoire", and for the licence to go with it: `website/ubuntu-font-licence.txt`.

## Screenshots stay up to date

**A pull request that visibly changes a plugin's window retakes its screenshots** in `docs/screenshots/`, which the README and the website both show. The screenshot is the largest thing on the page, so an old one misleads. Keep the file's name, and correct its `alt` text and caption in `README.md` and `site/index.html` if they no longer match. A plugin's first window gets its first screenshot the same way.

## Considered Options

- **A copy of the stylesheet in each site,** as before: the 69 copies had drifted into 8 versions, and most kept a green no window has.
- **One copy on the hub that every site links to:** less to download, but a site then breaks if it's served from anywhere else, which ADR 0016 keeps possible.
- **A web font service:** it would tell a third party about every visitor.

## Consequences

- `plugins/<repo>/site/index.html` opened from the repository has no style. `scripts/publish_site.py preview <repo> <new folder>` writes the site as it's published.
- A change to `website/` publishes every site the hub serves.
- Until the plugin's next release, its website can show a window slightly newer than the one people download.
- A change to a window's accent has to change its website's too, or the test fails.
