#!/usr/bin/env bash
# Builds the Linux packages of the bundle from the plugins' own Linux releases (ADR 0010).
#
#   ./installer/linux/build.sh                          # latest release of every plugin, every format whose tool is installed
#   ./installer/linux/build.sh --version 0.3.0          # stamp a version, as CI does
#   ./installer/linux/build.sh --releases releases.json  # exact releases, a file from installer/find_releases.py
#   ./installer/linux/build.sh --format deb             # one format; fails if its tool is missing
#   ./installer/linux/build.sh --skip-packages          # download and stage only (needs bash, curl, jq and unzip)
#   ./installer/linux/build.sh --arch aarch64           # the ARM64 packages; x86_64 by default
#
# For each plugin in plugins.json it downloads <repo>-plugins-linux.zip from the release (ADR 0010),
# or <repo>-plugins-linux-arm64.zip with --arch aarch64 (ADR 0012),
# checks that it holds one <Name>.vst3 folder and one <Name>.clap file at the top, and stages them in
# build/linux/root/usr/lib/vst3 and usr/lib/clap. Then it packages that payload into build/linux/installer:
#
#   open-plugins-bundle-<version>-linux-<amd64|arm64>.deb            Debian and Ubuntu (dpkg-deb)
#   open-plugins-bundle-<version>-linux-<x86_64|aarch64>.rpm         Fedora (rpmbuild)
#   open-plugins-bundle-<version>-linux-<x86_64|aarch64>.pkg.tar.zst Arch (makepkg)
#
# The packages install the plugins system-wide, to /usr/lib/vst3 and /usr/lib/clap.
# makepkg refuses to run as root, so the Arch package needs a normal user.
# Without --releases it needs python3 too, to look up the newest ones.
set -euo pipefail

version=0.0.0
releases=
formats=all
skip_packages=false
arch=x86_64
while [[ $# -gt 0 ]]; do
    case $1 in
        --version) version=$2; shift 2 ;;
        --releases) releases=$2; shift 2 ;;
        --format) formats=$2; shift 2 ;;
        --skip-packages) skip_packages=true; shift ;;
        --arch) arch=$2; shift 2 ;;
        *) echo "Unknown option: $1" >&2; exit 2 ;;
    esac
done
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Not a version: $version" >&2; exit 2; }
# The plugins' release zips: -linux for x86_64 and -linux-arm64 for aarch64 (ADR 0012).
case $arch in
    x86_64|amd64) arch=x86_64; deb_arch=amd64; zip_suffix=linux ;;
    aarch64|arm64) arch=aarch64; deb_arch=arm64; zip_suffix=linux-arm64 ;;
    *) echo "Unknown architecture: $arch (x86_64 or aarch64)" >&2; exit 2 ;;
esac

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
name=open-plugins-bundle
build=$root/build/linux
downloads=$build/downloads
staging=$build/staging
stage=$build/root
out=$build/installer
rm -rf "$build"
mkdir -p "$downloads" "$staging" "$stage/usr/lib/vst3" "$stage/usr/lib/clap" "$stage/usr/share/licenses/$name" "$out"

for tool in curl jq unzip; do
    command -v "$tool" >/dev/null || { echo "$tool not found" >&2; exit 1; }
done
releases_file=$build/releases.json
if [[ -n $releases ]]; then
    cp "$releases" "$releases_file"
else
    python3 "$root/installer/find_releases.py" "$releases_file"
fi

# Prints the SHA-256 of a file: sha256sum on Linux, shasum on a Mac.
sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1; }

bundled='{}'
while IFS=$'\t' read -r repo plugin; do
    release=$(jq -c --arg r "$repo" '.[$r] // empty' "$releases_file")
    if [[ -z $release ]]; then
        echo "::warning::$repo has no release yet, so it isn't in the bundle."
        continue
    fi
    tag=v$(jq -r .version <<< "$release")
    zip_name=$repo-plugins-$zip_suffix.zip
    url=$(jq -r --arg n "$zip_name" '.files[] | select(.name == $n) | .url' <<< "$release")
    if [[ -z $url && $arch == aarch64 ]]; then
        # Releases from before ADR 0012 have no ARM64 zip: the plugin joins with its next release.
        echo "::warning::$repo $tag has no $zip_name, so it isn't in the ARM64 packages."
        continue
    fi
    [[ -n $url ]] || { echo "$repo $tag has no $zip_name" >&2; exit 1; }

    echo "$plugin $tag"
    curl -sSfL -H 'User-Agent: open-plugins-bundle' -o "$downloads/$zip_name" "$url"
    expected=$(jq -r --arg n "$zip_name" '.files[] | select(.name == $n) | .sha256' <<< "$release")
    [[ $(sha256 "$downloads/$zip_name") == "$expected" ]] || { echo "$repo $tag: $zip_name doesn't match its checksum" >&2; exit 1; }
    dir=$staging/$repo
    mkdir -p "$dir"
    unzip -q "$downloads/$zip_name" -d "$dir"

    # The zip holds exactly one <Name>.vst3 folder and one <Name>.clap file at the top (ADR 0007).
    vst3_count=$(find "$dir" -mindepth 1 -maxdepth 1 -type d -name '*.vst3' | wc -l | tr -d ' ')
    clap_count=$(find "$dir" -mindepth 1 -maxdepth 1 -type f -name '*.clap' | wc -l | tr -d ' ')
    if [[ $vst3_count -ne 1 || $clap_count -ne 1 ]]; then
        echo "$zip_name should hold one .vst3 folder and one .clap file at the top" >&2
        exit 1
    fi
    vst3=$(find "$dir" -mindepth 1 -maxdepth 1 -type d -name '*.vst3')
    clap=$(find "$dir" -mindepth 1 -maxdepth 1 -type f -name '*.clap')
    # Two plugins with the same bundle name would overwrite each other.
    if [[ -e "$stage/usr/lib/vst3/$(basename "$vst3")" || -e "$stage/usr/lib/clap/$(basename "$clap")" ]]; then
        echo "$repo's bundles have a name another plugin already uses" >&2
        exit 1
    fi
    cp -a "$vst3" "$stage/usr/lib/vst3/"
    cp -a "$clap" "$stage/usr/lib/clap/"
    bundled=$(jq -c --arg r "$repo" --arg t "$tag" '. + {($r): $t}' <<< "$bundled")
done < <(jq -r '.[] | [.repo, .name] | @tsv' "$root/plugins.json")

[[ $bundled != '{}' ]] || { echo "No plugin has a Linux ($arch) release yet." >&2; exit 1; }
printf '%s\n' "$bundled" > "$build/manifest.json"
cp "$root/COPYING" "$stage/usr/share/licenses/$name/COPYING"
echo "Staged $(jq length <<< "$bundled") plugins in $stage"

[[ $skip_packages == true ]] && exit 0

# Runtime libraries the editor links against, by each distribution's package name. The same list
# as the plugins' own packages (open-lofi ADR 0017).
deb_depends='libasound2, libgl1, libx11-xcb1, libxcb1, libxkbcommon0, libxcursor1'
rpm_requires='alsa-lib, mesa-libGL, libX11-xcb, libxcb, libxkbcommon, libXcursor'
arch_depends="'alsa-lib' 'libglvnd' 'libxcb' 'libxkbcommon' 'libxcursor' 'libx11'"

homepage=https://github.com/hamelatoire-plugins/open-plugins/tree/main/bundle
summary='Every free hamelatoire-plugins plugin (VST3 and CLAP)'
description='One package with every plugin in the hamelatoire-plugins family, installed system-wide to /usr/lib/vst3 and /usr/lib/clap. Use it instead of the single-plugin packages, which install the same files.'

# The file list for the .rpm: the folders under usr/lib/vst3 as %dir, then every file. Quoted, since
# some bundle names have spaces ("Open Loudness Meter.vst3").
rpm_files() {
    (cd "$stage" && {
        find usr/lib/vst3 -mindepth 1 -type d | sed 's#^#%dir "/#; s#$#"#'
        find usr -type f | sed 's#^#"/#; s#$#"#'
    })
}

build_deb() {
    command -v dpkg-deb >/dev/null || { echo "dpkg-deb not found: the .deb is built on Debian or Ubuntu." >&2; return 1; }
    local pkg=$build/deb/$name
    local installed_size
    installed_size=$(du -sk "$stage" | cut -f1)
    mkdir -p "$pkg/DEBIAN"
    cp -a "$stage/usr" "$pkg/"
    cat > "$pkg/DEBIAN/control" <<EOF
Package: $name
Version: $version
Architecture: $deb_arch
Maintainer: hamelatoire <9772365+Hamelatoire@users.noreply.github.com>
Installed-Size: $installed_size
Depends: $deb_depends
Section: sound
Priority: optional
Homepage: $homepage
Description: $summary
 $description
EOF
    dpkg-deb --root-owner-group --build "$pkg" "$out/$name-$version-linux-$deb_arch.deb" >/dev/null
    echo "$out/$name-$version-linux-$deb_arch.deb"
}

build_rpm() {
    command -v rpmbuild >/dev/null || { echo "rpmbuild not found: the .rpm is built on Fedora (dnf install rpm-build)." >&2; return 1; }
    local top=$build/rpm
    mkdir -p "$top"/{BUILD,RPMS,SRPMS,BUILDROOT,SPECS}
    cat > "$top/SPECS/$name.spec" <<EOF
Name: $name
Version: $version
Release: 1%{?dist}
Summary: $summary
License: GPL-3.0-or-later
URL: $homepage
BuildArch: $arch
Requires: $rpm_requires

%global debug_package %{nil}

%description
$description

%install
mkdir -p %{buildroot}
cp -a $stage/usr %{buildroot}/

%files
$(rpm_files)
EOF
    rpmbuild -bb --quiet --target "$arch" --define "_topdir $top" "$top/SPECS/$name.spec"
    local rpm
    rpm=$(ls "$top"/RPMS/$arch/$name-$version-1*.$arch.rpm)
    cp "$rpm" "$out/$name-$version-linux-$arch.rpm"
    echo "$out/$name-$version-linux-$arch.rpm"
}

build_arch() {
    command -v makepkg >/dev/null || { echo "makepkg not found: the Arch package is built on Arch Linux." >&2; return 1; }
    [[ $(id -u) -ne 0 ]] || { echo "makepkg refuses to run as root: run this as a normal user." >&2; return 1; }
    local dir=$build/arch
    mkdir -p "$dir"
    # Packaging for the other architecture (aarch64 in the x86_64 archlinux container: Docker Hub
    # has no ARM64 image) sets CARCH in a copy of makepkg.conf and skips the strip, which would
    # use the host's binutils. The plugins come stripped.
    local arch_options="'!debug'"
    local config=()
    if [[ $arch != "$(uname -m)" ]]; then
        sed "s/^CARCH=.*/CARCH=\"$arch\"/" /etc/makepkg.conf > "$dir/makepkg.conf"
        config=(--config "$dir/makepkg.conf")
        arch_options="'!debug' '!strip'"
    fi
    cat > "$dir/PKGBUILD" <<EOF
pkgname=$name
pkgver=$version
pkgrel=1
pkgdesc='$summary'
arch=('$arch')
url='$homepage'
license=('GPL-3.0-or-later')
depends=($arch_depends)
options=($arch_options)
source=()

package() {
    cp -a "$stage/usr" "\$pkgdir/"
}
EOF
    (cd "$dir" && makepkg --force --nodeps --noconfirm "${config[@]}" >/dev/null)
    local pkg
    pkg=$(ls "$dir"/$name-$version-1-$arch.pkg.tar.zst)
    cp "$pkg" "$out/$name-$version-linux-$arch.pkg.tar.zst"
    echo "$out/$name-$version-linux-$arch.pkg.tar.zst"
}

wanted() { [[ $formats == all || ",$formats," == *",$1,"* ]]; }

built=()
if wanted deb; then
    if [[ $formats == all ]]; then
        command -v dpkg-deb >/dev/null && built+=("$(build_deb)") || echo "Skipping .deb: dpkg-deb not found." >&2
    else
        built+=("$(build_deb)")
    fi
fi
if wanted rpm; then
    if [[ $formats == all ]]; then
        command -v rpmbuild >/dev/null && built+=("$(build_rpm)") || echo "Skipping .rpm: rpmbuild not found." >&2
    else
        built+=("$(build_rpm)")
    fi
fi
if wanted arch; then
    if [[ $formats == all ]]; then
        command -v makepkg >/dev/null && built+=("$(build_arch)") || echo "Skipping Arch package: makepkg not found." >&2
    else
        built+=("$(build_arch)")
    fi
fi

[[ ${#built[@]} -gt 0 ]] || { echo "No package was built." >&2; exit 1; }
printf 'Built %s\n' "${built[@]}"
