#!/usr/bin/env python3
"""Reads plugins/<repo>/packaging.toml, what the scripts in packaging/ need to know about a plugin (ADR 0015).

    scripts/plugin_packaging.py open-limiter    # its values, as JSON

The file holds flat `key = "value"` lines and comments, which this reads itself: Python 3.10 has no
TOML reader. A plugin leaves out the keys of a format it doesn't have. An unknown key, or part of
a format's keys, is an error.
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# The family's AU manufacturer code, the same in every plugin. It's part of the saved identity (ADR 0010).
AU_MANUFACTURER = "Hmlt"

REQUIRED = ("title",)
# A plugin has all of a format's keys or none.
FORMATS = {
    "Audio Unit": ("au_type", "au_subtype", "au_identifier"),
    "AUv3": ("auv3_subtype", "auv3_identifier", "auv3_file_access"),
    "Windows installer": ("windows_app_id",),
    "macOS installer": ("macos_package",),
    "Linux packages": ("linux_package", "summary", "description"),
}
SHAPES = {
    "au_type": r"aufx|aumi|aumu|aumf",
    "au_subtype": r"[ -~]{4}",
    "au_identifier": r"[A-Za-z0-9.-]+",
    "auv3_subtype": r"[ -~]{4}",
    "auv3_identifier": r"[A-Za-z0-9.-]+",
    "auv3_file_access": r"yes|no",
    # Optional: "no" keeps an AUv3 out of the macOS installer.
    "macos_auv3": r"no",
    "windows_app_id": r"[0-9A-F]{8}(-[0-9A-F]{4}){3}-[0-9A-F]{12}",
    "macos_package": r"[A-Za-z0-9.-]+",
    "linux_package": r"[a-z0-9-]+",
    # They go inside quotes in a PKGBUILD, an .iss and a .spec, where these mean something.
    **{key: r"[^'\"\\\\$`%{}]+" for key in ("title", "summary", "description")},
}


def parse(text):
    """{key: value} of a packaging.toml. Raises ValueError saying what's wrong with it."""
    values = {}
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        m = re.fullmatch(r'(\w+) = "([^"\\\\]*)"', line)
        if not m:
            raise ValueError(f"not a `key = \"value\"` line: {line}")
        key, value = m.groups()
        if key not in SHAPES:
            raise ValueError(f"unknown key {key}")
        if key in values:
            raise ValueError(f"{key} is there twice")
        if not re.fullmatch(SHAPES[key], value):
            raise ValueError(f"{key} can't be {value!r}")
        values[key] = value
    for name, keys in {"plugin": REQUIRED, **FORMATS}.items():
        missing = [k for k in keys if k not in values]
        if missing and (name == "plugin" or len(missing) < len(keys)):
            raise ValueError(f"the {name} has no {' or '.join(missing)}")
    if "macos_auv3" in values and not ("auv3_subtype" in values and "macos_package" in values):
        raise ValueError("macos_auv3 is for a plugin with both an AUv3 and a macOS installer")
    if "auv3_subtype" in values:
        if "au_type" not in values:
            raise ValueError("the AUv3 needs an Audio Unit beside it, whose type it has")
        if values["auv3_subtype"] == values["au_subtype"]:
            raise ValueError("auv3_subtype must differ from au_subtype, or saved projects could open either")
    return values


def read(folder):
    """The values in a plugin's packaging.toml, or None if it has none, and so its own scripts."""
    path = Path(folder) / "packaging.toml"
    if not path.is_file():
        return None
    try:
        return parse(path.read_text(encoding="utf-8"))
    except ValueError as error:
        raise ValueError(f"{Path(folder).name}/packaging.toml: {error}") from None


def environment(values, folder, repo, crate, name, version):
    """The PLUGIN_* variables the scripts in packaging/ read."""
    return {
        **{f"PLUGIN_{key.upper()}": value for key, value in values.items()},
        "PLUGIN_AU_MANUFACTURER": AU_MANUFACTURER,
        "PLUGIN_ROOT": str(folder),
        "PLUGIN_TARGET": str(Path(folder) / "target"),
        "PLUGIN_REPO": repo,
        "PLUGIN_CRATE": crate,
        "PLUGIN_NAME": name,
        "PLUGIN_VERSION": version,
    }


if __name__ == "__main__":
    print(json.dumps(read(ROOT / "plugins" / sys.argv[1]), indent=2))
