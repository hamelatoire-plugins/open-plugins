#!/usr/bin/env bash
# Builds "$PLUGIN_TARGET/bundled/<name> AUv3.app", the host app that carries the AUv3 extension,
# from the universal CLAP beside it. macOS only, and it needs Xcode itself, not just the Command
# Line Tools: clap-wrapper links the appex with the Xcode generator. scripts/plugin_installers.py
# runs it and sets the PLUGIN_* values.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

bundled=${PLUGIN_TARGET:?}/bundled
clap=$bundled/${PLUGIN_NAME:?}.clap
[[ -d $clap ]] || { echo "$clap is missing. Run: cargo xtask bundle-universal $PLUGIN_CRATE --release" >&2; exit 1; }
if ! xcodebuild -version >/dev/null 2>&1; then
    echo "The AUv3 needs Xcode. Install it, then: sudo xcode-select -s /Applications/Xcode.app" >&2
    exit 1
fi
case ${PLUGIN_AUV3_FILE_ACCESS:?} in
    yes) entitlements=$here/auv3-file-access.entitlements ;;
    no) entitlements=$here/auv3.entitlements ;;
    *) echo "PLUGIN_AUV3_FILE_ACCESS must be yes or no" >&2; exit 1 ;;
esac

build=$PLUGIN_TARGET/auv3
cmake -S "$here" -B "$build" -G Xcode \
    -DCMAKE_OSX_ARCHITECTURES="arm64;x86_64" \
    -DCMAKE_OSX_DEPLOYMENT_TARGET="${AUV3_DEPLOYMENT_TARGET:-12.0}" \
    -DPLUGIN_CLAP="$clap" -DPLUGIN_NAME="$PLUGIN_NAME" -DPLUGIN_VERSION="$PLUGIN_VERSION" \
    -DPLUGIN_AU_TYPE="$PLUGIN_AU_TYPE" -DPLUGIN_AU_MANUFACTURER="$PLUGIN_AU_MANUFACTURER" \
    -DPLUGIN_AU_SUBTYPE="$PLUGIN_AU_SUBTYPE" -DPLUGIN_AU_IDENTIFIER="$PLUGIN_AU_IDENTIFIER" \
    -DPLUGIN_AUV3_SUBTYPE="$PLUGIN_AUV3_SUBTYPE" -DPLUGIN_AUV3_IDENTIFIER="$PLUGIN_AUV3_IDENTIFIER" \
    -DPLUGIN_AUV3_ENTITLEMENTS="$entitlements"
cmake --build "$build" --config Release --target plugin_auv3_app -- -quiet

app=$(find "$build" -name "$PLUGIN_NAME AUv3.app" -type d -prune | head -n 1)
[[ -n $app ]] || { echo "The build made no $PLUGIN_NAME AUv3.app" >&2; exit 1; }
appex=$app/Contents/PlugIns/$PLUGIN_NAME.appex
[[ -d $appex ]] || { echo "$app holds no $PLUGIN_NAME.appex" >&2; exit 1; }
# Embed the CLAP in the appex, where the wrapper loads it from. clap-wrapper v0.18.0 copies it
# next to the build folder's root instead, because an Xcode build puts the appex in Release/.
# Done in the build's own app too, since macOS may register the extension from there.
rm -rf "$appex/Contents/PlugIns/$PLUGIN_NAME.clap"
mkdir -p "$appex/Contents/PlugIns"
ditto "$clap" "$appex/Contents/PlugIns/$PLUGIN_NAME.clap"

# Sign inside out: the CLAP, the appex with its entitlements (without the sandbox macOS won't
# register it), then the app around it without --deep, which would strip those entitlements.
codesign --force --sign - "$appex/Contents/PlugIns/$PLUGIN_NAME.clap"
codesign --force --sign - --entitlements "$entitlements" "$appex"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"

out="$bundled/$PLUGIN_NAME AUv3.app"
rm -rf "$out"
ditto "$app" "$out"
echo "Built $out ($PLUGIN_VERSION)"
