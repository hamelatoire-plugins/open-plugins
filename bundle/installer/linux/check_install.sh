#!/usr/bin/env bash
# Checks what a bundle package put on this computer, or left behind, for CI (ADR 0010).
#
#   installer/linux/check_install.sh installed   # every plugin of the last build is in both folders
#   installer/linux/check_install.sh removed     # and none is once the package is removed
set -euo pipefail
shopt -s nullglob dotglob

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
case ${1:-} in
    installed)
        expected=$(jq length "$root/build/linux/manifest.json")
        for folder in /usr/lib/vst3 /usr/lib/clap; do
            found=("$folder"/*)
            [[ ${#found[@]} -eq $expected ]] || { echo "::error::$folder holds ${#found[@]} plugins, not $expected"; exit 1; }
        done ;;
    removed)
        left=(/usr/lib/vst3/*.vst3 /usr/lib/clap/*.clap)
        [[ ${#left[@]} -eq 0 ]] || { echo "::error::Removing the package left plugins behind: ${left[*]}"; exit 1; } ;;
    *) echo "usage: check_install.sh installed|removed" >&2; exit 2 ;;
esac
