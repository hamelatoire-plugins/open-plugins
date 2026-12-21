#!/usr/bin/env python3
"""Points a moved plugin's Cargo.toml at the workspace (ADR 0001, ADR 0004).

Removes its own [workspace] and [profile.*] sections (the root ones apply), and turns each
dependency the workspace pins into `{ workspace = true, ... }`, keeping the plugin's features.
Refuses a pin on a nice-plug revision other than the workspace's.
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PINNED = ["nice-plug", "nice-plug-egui", "egui", "nice-assert-no-alloc"]


def workspace_rev():
    text = (ROOT / "Cargo.toml").read_text()
    return re.search(r'^nice-plug = .*rev = "([0-9a-f]+)"', text, re.M).group(1)


def drop_sections(text, pattern):
    """Removes every [section] whose name matches, up to the next section."""
    out, skipping = [], False
    for line in text.splitlines(keepends=True):
        header = re.match(r"^\[([^\]]+)\]\s*$", line)
        if header:
            skipping = re.fullmatch(pattern, header.group(1)) is not None
        if not skipping:
            out.append(line)
    return re.sub(r"\n{3,}", "\n\n", "".join(out)).lstrip("\n")


def wire(text, rev):
    text = drop_sections(text, r"workspace|profile\..*")
    for name in PINNED:
        line = re.search(rf'^{re.escape(name)} = (\{{.*\}}|"[^"]*")\s*$', text, re.M)
        if not line:
            continue
        spec = line.group(1)
        other = re.search(r'rev = "([0-9a-f]+)"', spec)
        if other and other.group(1) != rev:
            sys.exit(f"{name} is pinned to {other.group(1)}, not the workspace's {rev}: bump it first.")
        features = re.search(r"features = (\[[^\]]*\])", spec)
        new = "{ workspace = true" + (f", features = {features.group(1)}" if features else "") + " }"
        text = text[: line.start(1)] + new + text[line.end(1):]
    return text


def main():
    path = Path(sys.argv[1])
    path.write_text(wire(path.read_text(), workspace_rev()))


if __name__ == "__main__":
    main()
