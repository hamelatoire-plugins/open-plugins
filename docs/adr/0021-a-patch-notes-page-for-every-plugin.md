---
status: proposed
---

# A patch notes page for every plugin, made when its site is published

A plugin's website has a page, `https://hamelatoire-plugins.github.io/<repo>/patch-notes.html`, linked from its header, that says what changed in each release. Nobody writes or edits it: `scripts/patch_notes.py` makes it from the plugin's GitHub releases each time the site is published. Open Gate has the first one.

- **A site asks for it by linking to it:** `<a class="notes" href="patch-notes.html">Patch notes</a>` in the header of its `index.html`. There is no list to keep.
- **Nothing in the page is particular to a plugin.** Its header, footer and `style.css` are the site's own, read from `index.html`, so a change there reaches both pages.
- **It works with both ways of serving the sites.** `assemble` in `publish_site.py` makes it, and both the push to `gh-pages` (ADR 0007) and the hub's build (ADR 0016) call that.
- **It works before and after releases move here.** It reads the release home's releases (`vX.Y.Z`) and this repository's (`<repo>/vX.Y.Z`, [ADR 0020](0020-publishing-releases-here.md)) and makes one list by version. While a plugin is released in both places, the one here is used. A plugin with no release home has only the ones here.
- **A withdrawn release isn't shown.** Marking it as a pre-release in either place is enough.

## How it stays right after a release

`pages.yml` runs `publish_site.py plan --stale` after every release, when `build.yml` starts it, and once a day. It makes each page again and compares it with the one the website serves. It publishes the sites that differ, and only those. So:

- a new release shows within minutes of being published;
- a release edited, withdrawn or published by hand shows within a day, or at once with `gh workflow run pages.yml -f plugin=<repo>`;
- a missed run is repaired by the next one.

If GitHub doesn't answer, the run fails and the old page stays up. A failed lookup is never read as "no releases".

## What the page shows

Most releases are only GitHub's list of merged pull requests, so the page tidies that:

- each line keeps its title and a short link to its pull request, without the author;
- the headings "What's Changed" and "Changes", the list of new contributors, the changelog link and the "Built from" line are left out;
- Dependabot's lines become one, "Update dependencies";
- the first release with no text says "The first release", and any other says no changes were listed.

**Every other line is shown, including work a visitor doesn't care about,** such as a change to the build. Leaving those out by guessing would sometimes hide a real change. To say it better, edit the release on GitHub: a paragraph written above the list is shown above it.

**Release text is never trusted as HTML.** Everything is escaped, and only `code`, **bold**, headings, lists and `https://` links are turned into markup. The tests in `test_patch_notes.py` hold this.

## Considered Options

- **Made while publishing (recommended):** works without JavaScript, can be found by search engines, and costs visitors no request to GitHub. It needs the site published again after a release, which the comparison does.
- **Made in the visitor's browser,** as `download.js` finds the downloads: always up to date, but GitHub allows 60 requests an hour for each internet address, shared with `download.js`. It shows nothing without JavaScript, and needs the same script copied to every site.
- **A `CHANGELOG.md` in each plugin:** better wording, but someone has to write it for every release, and it can disagree with the release.
- **A link to GitHub's releases page:** nothing to build, but it's a developer's page, with the files of every release and none of the site around it.
- **Running after every build on `main`,** as at first: it needs nothing in `build.yml`, but most merges release nothing, and each started a run. `build.yml` already starts `updates.yml` after a release, with the permission this needs, and the daily run finds a release edited by hand.

## Consequences

- A site can't have its own `patch-notes.html`: publishing stops if it does.
- The address is permanent, like the rest of the site ([ADR 0011](0011-website-addresses-stay-and-the-bundle-moves-in.md)).
- Building the hub reads the releases of every plugin whose site is there, one or two requests each. The workflow's token allows 1,000 an hour for each repository.
- The hub's build stops if GitHub doesn't answer about one plugin. The website then stays as it was, and the next run tries again.
- Pull request titles are now read by the plugin's users.
