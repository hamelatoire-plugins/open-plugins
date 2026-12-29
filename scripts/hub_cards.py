#!/usr/bin/env python3
"""Keeps the cards in hub/index.html in step with the plugins' releases (ADR 0016).

    scripts/hub_cards.py           # which cards are out of date
    scripts/hub_cards.py --write   # switch the ones marked "Coming soon" to Download, in hub/index.html
    scripts/hub_cards.py --issues  # open an issue for each one, unless it has one (GH_TOKEN)

The released plugins are those in releases.json, which updates.yml serves (ADR 0020).

- A card still marked "Coming soon" is switched: the badge and the "isn't out yet" text go, the
  picture and title link to the plugin's site, and "Follow on GitHub" becomes Download and Source.
  Only once that site is live with a #download section.
- A released plugin with no card needs one written: its category and description are a judgement.

A list that can't be read is an error, never "nothing released". Run by hub-cards.yml, which only
opens issues: a pull request opened with a workflow's own token starts no checks. Runs on Python 3.10.
"""

import argparse
import json
import re
import subprocess
import sys

from publish_site import ADDRESS, HERE, OWNER, ROOT, fetch

PAGE = ROOT / "hub/index.html"
RELEASES = "open-plugins/releases.json"
# The owner keeps Open Lo-fi off the hub.
SKIP = {"open-lofi"}

ARTICLE = re.compile(r'<article class="plugin">.*?</article>', re.S)
BADGE = re.compile(r'\s*<span class="badge">Coming soon</span>')
UNRELEASED_SENTENCE = re.compile(r"\s*[^.<>]*(?:Coming soon|isn't out yet|is not out yet|not released yet)[^.<>]*\.", re.I)


def released_plugins(served=fetch):
    """{plugin: version} of every released plugin that belongs on the hub."""
    versions = json.loads(served(RELEASES) or b"{}")
    if not versions:
        raise SystemExit(f"{ADDRESS}/{RELEASES} lists no plugin, which can't be right")
    return {repo: version for repo, version in sorted(versions.items()) if repo not in SKIP}


def site_ready(repo, served=fetch):
    """Whether the plugin's own page is live, with the section the Download button opens."""
    return b'id="download"' in (served(f"{repo}/") or b"")


def sources(repo):
    """Where a card's code link can point: the plugin's own repository, or its folder here if it has none."""
    return [f"https://github.com/{OWNER}/{repo}", f"https://github.com/{HERE}/tree/main/plugins/{repo}"]


def cards_for(html, repo):
    """The cards that link to exactly this plugin: open-compressor isn't open-multiband-compressor."""
    links = [f"{ADDRESS}/{repo}/", *(f'{source}"' for source in sources(repo))]
    return [card for card in ARTICLE.findall(html) if any(link in card for link in links)]


def is_unreleased(card):
    return "Coming soon" in card or "Follow on GitHub" in card or "isn't out yet" in card


def release_card(card, repo):
    """The card as a released plugin's."""
    site = f"{ADDRESS}/{repo}/"
    source = "|".join(re.escape(s) for s in sources(repo))
    card = BADGE.sub("", card)
    card = re.sub(r"(<p>)(.*?)(</p>)", lambda m: m[1] + UNRELEASED_SENTENCE.sub("", m[2]).strip() + m[3], card, flags=re.S)
    card = re.sub(rf'(<a class="thumb" href="|<h3><a href=")(?:{source})/?"', lambda m: f'{m[1]}{site}"', card)
    card = re.sub(r"<h3>(?!<a )(.*?)</h3>", lambda m: f'<h3><a href="{site}">{m[1]}</a></h3>', card, flags=re.S)
    return re.sub(
        rf'([ \t]*)<a class="button(?: primary)?" href="({source})/?">Follow on GitHub</a>',
        lambda m: f'{m[1]}<a class="button primary" href="{site}#download">Download</a>\n{m[1]}<a class="button" href="{m[2]}">Source</a>',
        card,
    )


def sync(html, released, ready=site_ready):
    """(the page with its cards switched, the plugins switched, those with no card, {plugin: why it was left alone})."""
    switched, missing, left = [], [], {}
    for repo in released:
        cards = cards_for(html, repo)
        if not cards:
            missing.append(repo)
        elif len(cards) > 1:
            left[repo] = f"it has {len(cards)} cards"
        elif is_unreleased(cards[0]):
            new = release_card(cards[0], repo)
            if not ready(repo):
                left[repo] = f"{ADDRESS}/{repo}/ isn't live with a #download section yet"
            elif is_unreleased(new) or f'href="{ADDRESS}/{repo}/#download"' not in new:
                left[repo] = "its card has an unusual shape: switch it by hand"
            else:
                html = html.replace(cards[0], new)
                switched.append(repo)
    return html, switched, missing, left


def gh(*args):
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout


def open_issues(switched, missing, released, run=gh):
    """Opens the issues that aren't open already. Returns their titles."""
    wanted = {f"Show {repo} as released on the hub":
              f"{repo} {released[repo]} is out and its website is live, but its card still says it isn't. "
              "Run `scripts/hub_cards.py --write` and open a pull request with the change to `hub/index.html`."
              for repo in switched}
    wanted |= {f"Add {repo} to the hub":
               f"{repo} {released[repo]} is out but has no card on the hub. Add one to `hub/index.html`: copy the shape of a "
               "released card in the category where a visitor would look for it."
               for repo in missing}
    if not wanted:
        return []
    there = {issue["title"] for issue in json.loads(run("issue", "list", "-R", HERE, "--state", "open", "--limit", "1000", "--json", "title"))}
    new = [title for title in wanted if title not in there]
    for title in new:
        run("issue", "create", "-R", HERE, "--title", title, "--body", wanted[title])
    return new


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--write", action="store_true", help="switch the cards in hub/index.html")
    group.add_argument("--issues", action="store_true", help="open an issue for each card to change")
    args = parser.parse_args(argv)

    released = released_plugins()
    html, switched, missing, left = sync(PAGE.read_text(encoding="utf-8"), released)
    print(f"Released plugins: {len(released)}. Cards to switch: {', '.join(switched) or 'none'}. Cards to write: {', '.join(missing) or 'none'}")
    for repo, why in left.items():
        print(f"::notice::{repo} was left alone: {why}")
    if args.write and switched:
        PAGE.write_text(html, encoding="utf-8")
    if args.issues:
        for title in open_issues(switched, missing, released):
            print(f"Opened: {title}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
