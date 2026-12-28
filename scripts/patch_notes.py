"""The patch notes page of a plugin's website, made from its releases while the site is published (ADR 0021).

A site gets one by linking to it: `<a href="patch-notes.html">Patch notes</a>` in the header of its
index.html. The page takes its header, footer and style.css from that index.html, so nothing here is
particular to a plugin. publish_site.py calls this and does the network's part; nothing here reads
the network or the disk. To look at a page: scripts/publish_site.py preview <repo> <new folder>.
Runs on Python 3.10.
"""

import datetime
import html
import re

from release_plan import VERSION

PAGE = "patch-notes.html"
LINK = f'href="{PAGE}"'

# Written by GitHub or publish_release.py, and nothing a visitor needs.
COMMENT = re.compile(r"<!--.*?-->", re.S)
NOT_NOTES = re.compile(r"\*\*Full Changelog\*\*:|Built from \[[^\]]*\]\([^)]*\), where this plugin's source now lives\.")
EMPTY_HEADINGS = {"what's changed", "changes"}
CONTRIBUTORS = "new contributors"
DEPENDABOT = re.compile(r" by @dependabot\[bot\] in \S+$|^Bump (the )?\S+( group with \d+ updates?| from \S+ to \S+)\b")

PULL = r"https://github\.com/[\w.-]+/[\w.-]+/pull/(?P<number>\d+)"
# How a line names its pull request: GitHub's own notes, publish_release.py's, and a commit that moved in.
PULLS = [re.compile(rf" by @\S+ in (?P<url>{PULL})$"), re.compile(rf" \(\[[^\]]*\]\((?P<url>{PULL})\)\)$"), re.compile(r" \(#(?P<number>\d+)\)$")]
INLINE = re.compile(r"`(?P<code>[^`]+)`|\*\*(?P<bold>.+?)\*\*|\[(?P<text>[^\]]+)\]\((?P<to>https://[^\s)]+)\)|(?P<url>https://[^\s<>]*[^\s<>.,;:!?)'\"])")

STYLE = """
    .release { padding: 28px 0; }
    .release h2 { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 14px; font-size: 1.3rem; }
    .release time { color: var(--muted); font-size: 0.9rem; font-weight: 400; }
    .release h3 { font-size: 1.05rem; margin: 20px 0 4px; }
    .release ul { margin: 8px 0 12px; padding-left: 20px; }
    .release li { margin: 4px 0; }
    .release p, .release li { max-width: 46rem; overflow-wrap: anywhere; }
    .release .pull, .release .more { font-size: 0.85rem; }
    .release .pull { color: var(--muted); white-space: nowrap; }
"""


def wanted(index):
    """Whether a site's index.html links to a patch notes page, and so gets one."""
    return LINK in index


def versions(repo, home, here):
    """[(version, release)], newest first, from the releases in the release home and in this repository (ADR 0020).

    The same version can be in both. A withdrawn one is a pre-release, perhaps in only one of them so far.
    """
    found, withdrawn = {}, set()
    for releases, prefix in ((home, "v"), (here, f"{repo}/v")):
        for release in releases:
            tag = release["tag_name"]
            version = tag[len(prefix):]
            if release["draft"] or not tag.startswith(prefix) or not VERSION.fullmatch(version):
                continue
            if release["prerelease"]:
                withdrawn.add(version)
            found[version] = release
    kept = [(version, release) for version, release in found.items() if version not in withdrawn]
    return sorted(kept, key=lambda entry: tuple(map(int, entry[0].split("."))), reverse=True)


def inline(text):
    """Text as HTML: code, bold and https links, and everything else escaped, HTML included."""
    parts, end = [], 0
    for m in INLINE.finditer(text):
        parts.append(html.escape(text[end:m.start()]))
        if m["code"]:
            parts.append(f"<code>{html.escape(m['code'])}</code>")
        elif m["bold"]:
            parts.append(f"<strong>{html.escape(m['bold'])}</strong>")
        else:
            url = m["to"] or m["url"]
            parts.append(f'<a href="{html.escape(url)}">{html.escape(m["text"] or url)}</a>')
        end = m.end()
    return "".join(parts) + html.escape(text[end:])


def item(text, pulls):
    """A list item, with its pull request as a short link. `pulls` is where a bare (#17) points."""
    for pattern in PULLS:
        if m := pattern.search(text):
            url = m.groupdict().get("url") or f"{pulls}/{m['number']}"
            return f'{inline(text[:m.start()])} <a class="pull" href="{html.escape(url)}">#{m["number"]}</a>'
    return inline(text)


def body(text, pulls):
    """A release's text as HTML: headings, lists and paragraphs. Empty if it says nothing about changes."""
    blocks, skipping, updates = [], False, False

    def add(kind, content, new=False):
        """Adds to the last block if it's of this kind, unless a blank line ended it."""
        if new or not blocks or blocks[-1][0] != kind:
            blocks.append((kind, []))
        blocks[-1][1].append(content)

    blank = True
    for line in COMMENT.sub("", text or "").splitlines():
        line = line.strip()
        if not line:
            blank = True
            continue
        if m := re.match(r"#{1,6}\s+(.*)", line):
            title = m[1].replace("’", "'").strip().lower()
            skipping = title == CONTRIBUTORS
            if not skipping and title not in EMPTY_HEADINGS:
                add("h3", m[1], new=True)
        elif skipping or NOT_NOTES.match(line):
            pass
        elif m := re.match(r"[*-]\s+(.*)", line):
            if DEPENDABOT.search(m[1]):
                updates = True
            else:
                add("ul", m[1])
        elif blocks and blocks[-1][0] == "ul" and not blank:
            blocks[-1][1][-1] += f" {line}"
        else:
            add("p", line, new=blank)
        blank = False
    if updates:
        add("ul", "Update dependencies")

    parts = []
    for kind, lines in blocks:
        if kind == "ul":
            parts += ["<ul>", *(f"  <li>{item(line, pulls)}</li>" for line in lines), "</ul>"]
        else:
            parts.append(f"<{kind}>{inline(' '.join(lines))}</{kind}>")
    return "\n".join(f"        {part}" for part in parts)


def date(published):
    day = datetime.date.fromisoformat(published[:10])
    return f'<time datetime="{day}">{day.day} {day:%B %Y}</time>'


def section(version, release, first, pulls):
    changes = body(release["body"], pulls) or f"        <p>{'The first release.' if first else 'No changes were listed for this release.'}</p>"
    return f"""    <section class="release" id="v{version}">
      <div class="wrap">
        <h2>{version} {date(release["published_at"])}</h2>
{changes}
        <a class="more" href="{html.escape(release["html_url"])}">{version} on GitHub</a>
      </div>
    </section>
"""


def part(index, pattern, name):
    m = re.search(pattern, index, re.S)
    if not m:
        raise SystemExit(f"index.html has no {name}, which its {PAGE} copies")
    return m[0]


def page(index, repo, releases, owner):
    """The whole page, from the site's index.html and what versions() gives. The same input always gives the same page."""
    name = html.escape(html.unescape(re.search(r'content="([^"]*)"', part(index, r'<meta property="og:title"[^>]*>', "og:title"))[1]))
    # The header's own links work from here too: "#download" is on the main page.
    header = part(index, r"<header\b.*?</header>", "header").replace('href="#', 'href="./#').replace(LINK, f'{LINK} aria-current="page"')
    links = "\n".join(f"  {link}" for link in re.findall(r"<link\b[^>]*>", part(index, r"<head\b.*?</head>", "head")))
    pulls = f"https://github.com/{owner}/{repo}/pull"
    oldest = releases[-1][0] if releases else None
    sections = "".join(section(version, release, version == oldest, pulls) for version, release in releases)
    return f"""<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{name} patch notes</title>
  <meta name="description" content="What changed in each release of {name}.">
{links}
  <style>{STYLE}  </style>
</head>
<body>
  {header}

  <main>
    <div class="wrap">
      <h1>Patch notes</h1>
      <p>{f"What changed in each release of {name}, newest first." if releases else f"{name} has no release yet."}</p>
    </div>
{sections}  </main>

  {part(index, r"<footer.*?</footer>", "footer")}
</body>
</html>
"""
