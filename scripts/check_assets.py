#!/usr/bin/env python3
"""Refuses a release that would publish fewer kinds of asset than the plugin's last one.

    scripts/check_assets.py <previous version> <new version> <previous asset names...> -- <new asset names...>

Names are compared with their version taken out, so open-chorus-0.3.1-windows-setup.exe and
open-chorus-0.4.0-windows-setup.exe are the same kind. A plugin moved in before its installers,
Audio Unit or Linux packages are built here would otherwise lose them in its next release.
"""

import sys


def kinds(names, version):
    return {n.replace(version, "{v}") for n in names}


def main(argv):
    if "--" not in argv:
        sys.exit(__doc__)
    split = argv.index("--")
    previous_version, new_version, *previous = argv[:split]
    new = argv[split + 1:]
    missing = sorted(kinds(previous, previous_version) - kinds(new, new_version))
    for kind in missing:
        print(f"::error::The last release had {kind.replace('{v}', previous_version)}; this one has nothing of that kind.")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
