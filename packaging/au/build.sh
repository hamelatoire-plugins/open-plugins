#!/usr/bin/env bash
# Builds $PLUGIN_TARGET/bundled/<name>.component, a universal Audio Unit, from the universal CLAP
# beside it. macOS only. scripts/plugin_installers.py runs it and sets the PLUGIN_* values.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

bundled=${PLUGIN_TARGET:?}/bundled
clap=$bundled/${PLUGIN_NAME:?}.clap
[[ -d $clap ]] || { echo "$clap is missing. Run: cargo xtask bundle-universal $PLUGIN_CRATE --release" >&2; exit 1; }

build=$PLUGIN_TARGET/au
cmake -S "$here" -B "$build" -G "Unix Makefiles" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_OSX_ARCHITECTURES="arm64;x86_64" \
    -DCMAKE_OSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-10.13}" \
    -DPLUGIN_CLAP="$clap" -DPLUGIN_NAME="$PLUGIN_NAME" -DPLUGIN_VERSION="$PLUGIN_VERSION" \
    -DPLUGIN_AU_TYPE="$PLUGIN_AU_TYPE" -DPLUGIN_AU_MANUFACTURER="$PLUGIN_AU_MANUFACTURER" \
    -DPLUGIN_AU_SUBTYPE="$PLUGIN_AU_SUBTYPE" -DPLUGIN_AU_IDENTIFIER="$PLUGIN_AU_IDENTIFIER" \
    -DPLUGIN_AUV3_SUBTYPE="${PLUGIN_AUV3_SUBTYPE:-}"
cmake --build "$build" --config Release --target plugin_auv2 -j "$(sysctl -n hw.ncpu)"

component=$(find "$build" -name "$PLUGIN_NAME.component" -type d -prune | head -n 1)
rm -rf "${bundled:?}/${PLUGIN_NAME:?}.component"
cp -R "$component" "$bundled/"
codesign --force --deep --sign - "$bundled/$PLUGIN_NAME.component"
echo "Built $bundled/$PLUGIN_NAME.component ($PLUGIN_VERSION)"
