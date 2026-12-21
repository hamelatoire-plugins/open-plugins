#!/usr/bin/env python3
"""Stamps a release version into one plugin's Cargo.toml before CI builds it (ADR 0008).

    scripts/set_version.py open-tilt-eq 0.2.0

The plugins report CARGO_PKG_VERSION to the host, so this keeps each in step with its release.
"""

import re
import sys
from pathlib import Path

repo, version = sys.argv[1], sys.argv[2]
if not re.fullmatch(r"\d+\.\d+\.\d+", version):
    sys.exit(f"Not a version: {version}")
path = Path(__file__).resolve().parent.parent / "plugins" / repo / "Cargo.toml"
text = path.read_text(encoding="utf-8")
# Only the package's own version: the first `version =` line under [package].
new, count = re.subn(r'(\[package\][^\[]*?\nversion = )"[^"]*"', rf'\g<1>"{version}"', text, count=1)
if count != 1:
    sys.exit(f"No [package] version in {path}")
path.write_text(new, encoding="utf-8")
print(f"{repo}: version set to {version}")
