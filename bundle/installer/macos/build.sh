#!/usr/bin/env bash
# Builds the all-in-one macOS installer from the plugins' own GitHub releases.
#
#   ./installer/macos/build.sh                          # latest release of every plugin
#   ./installer/macos/build.sh --version 0.3.0          # stamp a version
#   ./installer/macos/build.sh --manifest pins.json     # exact tags, {"open-guitar-tuner": "v0.3.0", ...}
#   ./installer/macos/build.sh --skip-installer         # download and generate only (no pkgbuild)
#
# For each plugin in plugins.json it downloads <repo>-plugins-macos-universal.zip from the
# release (ADR 0009), unpacks it into build/macos/staging/<repo>, and makes one component
# package per format: VST3, CLAP and, when the zip has one, the Audio Unit. Then it writes
# build/macos/distribution.xml (the choices), versions.txt and manifest.json, and builds
# build/macos/installer/open-plugins-bundle-<version>-macos.pkg with productbuild.
#
# Optional signing, off unless set (the plugins themselves are only ad-hoc signed today):
#   MACOS_APP_IDENTITY        "Developer ID Application: ..." to codesign each plugin bundle
#   MACOS_INSTALLER_IDENTITY  "Developer ID Installer: ..." to sign the pkg
#   MACOS_KEYCHAIN            the keychain holding them (CI uses a temporary one)
#
# Needs bash, curl, jq and unzip; building the pkg needs macOS (pkgbuild, productbuild).
# Set GH_TOKEN to avoid GitHub's anonymous rate limit.
set -euo pipefail

version=0.0.0
manifest=
skip_installer=false
while [[ $# -gt 0 ]]; do
    case $1 in
        --version) version=$2; shift 2 ;;
        --manifest) manifest=$2; shift 2 ;;
        --skip-installer) skip_installer=true; shift ;;
        *) echo "Unknown option: $1" >&2; exit 2 ;;
    esac
done
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Not a version: $version" >&2; exit 2; }

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
org=hamelatoire-plugins
build=$root/build/macos
downloads=$build/downloads
staging=$build/staging
roots=$build/roots
packages=$build/packages
resources=$build/resources
rm -rf "$build"
mkdir -p "$downloads" "$staging" "$roots" "$packages" "$resources"

for tool in curl jq unzip; do
    command -v "$tool" >/dev/null || { echo "$tool not found" >&2; exit 1; }
done
pins='{}'
[[ -n $manifest ]] && pins=$(jq -c . "$manifest")

# A token lifts the API rate limit from 60 to 5000 requests an hour. CI sets GH_TOKEN.
token=${GH_TOKEN:-${GITHUB_TOKEN:-}}
api() {
    local args=(-sS -H 'Accept: application/vnd.github+json' -H 'User-Agent: open-plugins-bundle'
        -w '%{http_code}' -o "$build/response.json")
    [[ -n $token ]] && args+=(-H "Authorization: Bearer $token")
    curl "${args[@]}" "https://api.github.com/$1"
}

# The same identifier every release, so macOS upgrades the receipt in place (ADR 0009).
identifier() { echo "com.hamelatoire.bundle.$1.$2"; }

# The formats, each a choice in the installer. macOS ships bash 3.2, which has no associative
# arrays, hence these functions.
formats=(vst3 clap au)
format_title() { case $1 in vst3) echo VST3 ;; clap) echo CLAP ;; au) echo 'Audio Unit' ;; esac; }
format_folder() { case $1 in vst3) echo VST3 ;; clap) echo CLAP ;; au) echo Components ;; esac; }
format_extension() { case $1 in au) echo component ;; *) echo "$1" ;; esac; }

xml() { sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' -e 's/"/\&quot;/g' <<< "$1"; }

# Install the bundle as is, wherever it is, instead of following a copy the user moved
# (BundleIsRelocatable), and replace it even when the installed copy is newer, as the Windows
# installer does (BundleIsVersionChecked).
component_plist() {
    pkgbuild --analyze --root "$1" "$2" >/dev/null
    plutil -convert xml1 "$2"
    perl -0pi -e 's{(<key>Bundle(?:IsRelocatable|IsVersionChecked)</key>\s*)<true/>}{$1<false/>}g' "$2"
}

sign_bundle() {
    [[ -z ${MACOS_APP_IDENTITY:-} ]] && return
    local args=(--force --timestamp --options runtime --sign "$MACOS_APP_IDENTITY")
    [[ -n ${MACOS_KEYCHAIN:-} ]] && args+=(--keychain "$MACOS_KEYCHAIN")
    # Inside out: the CLAP inside an Audio Unit first.
    local nested
    while IFS= read -r -d '' nested; do codesign "${args[@]}" "$nested"; done \
        < <(find "$1/Contents" -mindepth 2 -maxdepth 2 -path '*/PlugIns/*' -print0)
    codesign "${args[@]}" "$1"
}

choices=()
hidden=()
outline_plugins=()
outline_hidden=()
pkg_refs=()
versions=()
bundled='{}'
count=0
total=$(jq length "$root/plugins.json")

while IFS=$'\t' read -r repo name description; do
    pin=$(jq -r --arg r "$repo" '.[$r] // empty' <<< "$pins")
    path=latest
    [[ -n $pin ]] && path=tags/$pin
    status=$(api "repos/$org/$repo/releases/$path")
    if [[ $status == 404 ]]; then
        [[ -n $pin ]] && { echo "$repo has no release $pin" >&2; exit 1; }
        echo "::warning::$repo has no release yet, so it isn't in the bundle."
        continue
    fi
    [[ $status == 200 ]] || { echo "GitHub answered $status for $repo: $(cat "$build/response.json")" >&2; exit 1; }
    tag=$(jq -r .tag_name "$build/response.json")
    zip_name=$repo-plugins-macos-universal.zip
    url=$(jq -r --arg n "$zip_name" '.assets[] | select(.name == $n) | .browser_download_url' "$build/response.json")
    [[ -n $url ]] || { echo "$repo $tag has no $zip_name" >&2; exit 1; }

    echo "$name $tag"
    curl -sSfL -H 'User-Agent: open-plugins-bundle' -o "$downloads/$zip_name" "$url"
    dir=$staging/$repo
    mkdir -p "$dir"
    if command -v ditto >/dev/null; then ditto -x -k "$downloads/$zip_name" "$dir"; else unzip -q "$downloads/$zip_name" -d "$dir"; fi

    # The zip holds <Name>.vst3, <Name>.clap and, for most plugins, <Name>.component, all
    # bundles (folders) named after bundler.toml (ADR 0009).
    for format in "${formats[@]}"; do
        extension=$(format_extension "$format")
        unset "found_$format"
        matches=()
        while IFS= read -r -d '' match; do matches+=("$match"); done \
            < <(find "$dir" -mindepth 1 -maxdepth 1 -type d -name "*.$extension" -print0)
        if [[ ${#matches[@]} -gt 1 || ( ${#matches[@]} -eq 0 && $format != au ) ]]; then
            echo "$zip_name should hold one .vst3, one .clap and at most one .component bundle" >&2
            exit 1
        fi
        [[ ${#matches[@]} -eq 1 ]] && printf -v "found_$format" '%s' "${matches[0]}"
    done

    plugin_version=${tag#v}
    choice_plugin=plugin.$repo
    choices+=("    <choice id=\"$choice_plugin\" title=\"$(xml "$name") $tag\" description=\"$(xml "$description")\"/>")
    outline_plugins+=("      <line choice=\"$choice_plugin\"/>")
    for format in "${formats[@]}"; do
        found=found_$format
        bundle=${!found:-}
        [[ -n $bundle ]] || continue
        id=$(identifier "$repo" "$format")
        payload=$roots/$repo.$format
        mkdir -p "$payload"
        mv "$bundle" "$payload/"
        sign_bundle "$payload/$(basename "$bundle")"
        if [[ $skip_installer == false ]]; then
            component_plist "$payload" "$build/$repo.$format.plist"
            pkgbuild --quiet --root "$payload" --component-plist "$build/$repo.$format.plist" \
                --install-location "/Library/Audio/Plug-Ins/$(format_folder "$format")" \
                --identifier "$id" --version "$plugin_version" "$packages/$repo.$format.pkg"
        fi
        # Installed when both the plugin and the format are ticked. The user never sees it.
        hidden+=("    <choice id=\"$id\" visible=\"false\" selected=\"choices['$choice_plugin'].selected &amp;&amp; choices['format.$format'].selected\">"
            "      <pkg-ref id=\"$id\"/>"
            "    </choice>")
        outline_hidden+=("    <line choice=\"$id\"/>")
        pkg_refs+=("  <pkg-ref id=\"$id\" version=\"$plugin_version\" onConclusion=\"none\">$repo.$format.pkg</pkg-ref>")
    done

    versions+=("$name $tag")
    bundled=$(jq -c --arg r "$repo" --arg t "$tag" '. + {($r): $t}' <<< "$bundled")
    count=$((count + 1))
done < <(jq -r '.[] | [.repo, .name, .description] | @tsv' "$root/plugins.json")

[[ $count -gt 0 ]] || { echo 'No plugin has a release, so there is nothing to bundle.' >&2; exit 1; }

format_choices=()
for format in "${formats[@]}"; do
    format_choices+=("    <choice id=\"format.$format\" title=\"$(format_title "$format")\" description=\"Installs to /Library/Audio/Plug-Ins/$(format_folder "$format")\"/>")
done

{
    echo '<?xml version="1.0" encoding="utf-8"?>'
    echo '<!-- Generated by build.sh. Do not edit. -->'
    echo '<installer-gui-script minSpecVersion="2">'
    echo '  <title>Open Plugins Bundle</title>'
    echo '  <welcome file="welcome.txt"/>'
    echo '  <license file="COPYING.txt"/>'
    echo '  <options customize="always" require-scripts="false" rootVolumeOnly="true" hostArchitectures="arm64,x86_64"/>'
    echo '  <domains enable_localSystem="true" enable_currentUserHome="false" enable_anywhere="false"/>'
    echo '  <choices-outline>'
    echo '    <line choice="formats">'
    for format in "${formats[@]}"; do echo "      <line choice=\"format.$format\"/>"; done
    echo '    </line>'
    echo '    <line choice="plugins">'
    printf '%s\n' "${outline_plugins[@]}"
    echo '    </line>'
    printf '%s\n' "${outline_hidden[@]}"
    echo '  </choices-outline>'
    echo '  <choice id="formats" title="Plugin formats" description="The formats to install. Each plugin is installed in every ticked format."/>'
    printf '%s\n' "${format_choices[@]}"
    echo '  <choice id="plugins" title="Plugins" description="The plugins to install."/>'
    printf '%s\n' "${choices[@]/#    /  }"
    printf '%s\n' "${hidden[@]/#    /  }"
    printf '%s\n' "${pkg_refs[@]}"
    echo '</installer-gui-script>'
} > "$build/distribution.xml"

printf '%s\n' "${versions[@]}" > "$build/versions.txt"
jq . <<< "$bundled" > "$build/manifest.json"
{
    echo "Open Plugins Bundle $version"
    echo
    echo "Free, GPL audio plugins from hamelatoire-plugins. Choose Customize to pick the plugins and formats (VST3, CLAP, Audio Unit). They go to /Library/Audio/Plug-Ins, where every host looks."
    echo
    echo "This bundle holds:"
    echo
    sed 's/^/- /' "$build/versions.txt"
} > "$resources/welcome.txt"
cp "$root/COPYING" "$resources/COPYING.txt"
echo "Bundled $count of $total plugins."

[[ $skip_installer == true ]] && exit 0

command -v productbuild >/dev/null || { echo 'productbuild not found: the pkg can only be built on macOS.' >&2; exit 1; }
out=$build/installer/open-plugins-bundle-$version-macos.pkg
mkdir -p "$build/installer"
args=(--distribution "$build/distribution.xml" --package-path "$packages" --resources "$resources" --version "$version")
if [[ -n ${MACOS_INSTALLER_IDENTITY:-} ]]; then
    args+=(--sign "$MACOS_INSTALLER_IDENTITY" --timestamp)
    [[ -n ${MACOS_KEYCHAIN:-} ]] && args+=(--keychain "$MACOS_KEYCHAIN")
fi
echo "Building Open Plugins Bundle $version"
productbuild "${args[@]}" "$out"
echo "$out"
