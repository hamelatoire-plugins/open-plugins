#!/usr/bin/env bash
# Builds one Linux package from the bundles in $PLUGIN_TARGET/bundled, into $PLUGIN_TARGET/installer:
#
#   build.sh deb <x86_64|aarch64>    <repo>-<version>-linux-<amd64|arm64>.deb            Debian and Ubuntu (dpkg-deb)
#   build.sh rpm <x86_64|aarch64>    <repo>-<version>-linux-<x86_64|aarch64>.rpm         Fedora (rpmbuild)
#   build.sh arch <x86_64|aarch64>   <repo>-<version>-linux-<x86_64|aarch64>.pkg.tar.zst Arch (makepkg)
#
# scripts/plugin_installers.py runs it and sets the PLUGIN_* values. The packages
# install system-wide: /usr/lib/vst3 and /usr/lib/clap. makepkg refuses to run as root, so the Arch
# package needs a normal user.
set -euo pipefail

format=${1:-}
wanted=${2:-}
repo=${PLUGIN_LINUX_PACKAGE:?}
version=${PLUGIN_VERSION:?}
name=${PLUGIN_NAME:?}
target=${PLUGIN_TARGET:?}
bundled=$target/bundled
build=$target/linux
stage=$build/root
out=$target/installer

[[ -d $bundled/$name.vst3 ]] || { echo "$bundled/$name.vst3 is missing. Run: cargo xtask bundle $PLUGIN_CRATE --release" >&2; exit 1; }
[[ -f $bundled/$name.clap ]] || { echo "$bundled/$name.clap is missing. Run: cargo xtask bundle $PLUGIN_CRATE --release" >&2; exit 1; }

# The architecture the bundles were built for: x86_64 or aarch64. The .clap is an ELF file,
# whose machine field (byte 18) says which: 0x3e is x86_64 and 0xb7 is aarch64.
machine=$(od -An -tx1 -j18 -N1 "$bundled/$name.clap" | tr -d ' \n')
case $machine in
    3e) arch=x86_64; deb_arch=amd64 ;;
    b7) arch=aarch64; deb_arch=arm64 ;;
    *) echo "$bundled/$name.clap is neither an x86_64 nor an aarch64 build (ELF machine 0x$machine)." >&2; exit 1 ;;
esac
[[ $arch == "$wanted" ]] || { echo "Asked for $wanted, but $bundled/$name.clap is an $arch build." >&2; exit 1; }

rm -rf "${build:?}"
mkdir -p "$stage/usr/lib/vst3" "$stage/usr/lib/clap" "$stage/usr/share/licenses/$repo" "$out"

# The payload every format installs. Copied with its modes, since the plugin files must stay executable.
cp -a "$bundled/$name.vst3" "$stage/usr/lib/vst3/$name.vst3"
cp -a "$bundled/$name.clap" "$stage/usr/lib/clap/$name.clap"
cp "$PLUGIN_ROOT/COPYING" "$stage/usr/share/licenses/$repo/COPYING"

# Runtime libraries the editor links against, by each distribution's package name.
deb_depends='libasound2, libgl1, libx11-xcb1, libxcb1, libxkbcommon0, libxcursor1'
rpm_requires='alsa-lib, mesa-libGL, libX11-xcb, libxcb, libxkbcommon, libXcursor'
arch_depends="'alsa-lib' 'libglvnd' 'libxcb' 'libxkbcommon' 'libxcursor' 'libx11'"

homepage=https://github.com/hamelatoire-plugins/$PLUGIN_REPO
summary=$PLUGIN_SUMMARY
description=$PLUGIN_DESCRIPTION

build_deb() {
    command -v dpkg-deb >/dev/null || { echo "dpkg-deb not found: the .deb is built on Debian or Ubuntu." >&2; return 1; }
    local pkg=$build/deb/$repo
    local installed_size
    installed_size=$(du -sk "$stage" | cut -f1)
    mkdir -p "$pkg/DEBIAN"
    cp -a "$stage/usr" "$pkg/"
    cat > "$pkg/DEBIAN/control" <<EOF
Package: $repo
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
    dpkg-deb --root-owner-group --build "$pkg" "$out/$PLUGIN_REPO-$version-linux-$deb_arch.deb" >/dev/null
    echo "$out/$PLUGIN_REPO-$version-linux-$deb_arch.deb"
}

build_rpm() {
    command -v rpmbuild >/dev/null || { echo "rpmbuild not found: the .rpm is built on Fedora (dnf install rpm-build)." >&2; return 1; }
    local top=$build/rpm
    mkdir -p "$top"/{BUILD,RPMS,SRPMS,BUILDROOT,SPECS}
    cat > "$top/SPECS/$repo.spec" <<EOF
Name: $repo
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
cp -a "$stage/usr" %{buildroot}/

%files
"/usr/lib/vst3/$name.vst3"
"/usr/lib/clap/$name.clap"
%license /usr/share/licenses/$repo/COPYING
EOF
    rpmbuild -bb --quiet --target "$arch" --define "_topdir $top" "$top/SPECS/$repo.spec"
    local rpm
    rpm=$(ls "$top/RPMS/$arch/$repo-$version"-1*."$arch.rpm")
    cp "$rpm" "$out/$PLUGIN_REPO-$version-linux-$arch.rpm"
    echo "$out/$PLUGIN_REPO-$version-linux-$arch.rpm"
}

build_arch() {
    command -v makepkg >/dev/null || { echo "makepkg not found: the Arch package is built on Arch Linux." >&2; return 1; }
    [[ $(id -u) -ne 0 ]] || { echo "makepkg refuses to run as root: run this as a normal user." >&2; return 1; }
    local dir=$build/arch
    mkdir -p "$dir"
    local arch_options="'!debug'"
    local config=()
    if [[ $arch != "$(uname -m)" ]]; then
        sed "s/^CARCH=.*/CARCH=\"$arch\"/" /etc/makepkg.conf > "$dir/makepkg.conf"
        config=(--config "$dir/makepkg.conf")
        arch_options="'!debug' '!strip'"
    fi
    # The PKGBUILD takes the staged payload from its own folder's parent, so it needs no source files.
    cat > "$dir/PKGBUILD" <<EOF
pkgname=$repo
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
    cp -a "\$startdir/../root/usr" "\$pkgdir/"
}
EOF
    (cd "$dir" && makepkg --force --nodeps --noconfirm "${config[@]}" >/dev/null)
    local pkg
    pkg=$(ls "$dir/$repo-$version-1-$arch.pkg.tar.zst")
    cp "$pkg" "$out/$PLUGIN_REPO-$version-linux-$arch.pkg.tar.zst"
    echo "$out/$PLUGIN_REPO-$version-linux-$arch.pkg.tar.zst"
}

case $format in
    deb) build_deb ;;
    rpm) build_rpm ;;
    arch) build_arch ;;
    *) echo "Usage: build.sh <deb|rpm|arch> <x86_64|aarch64>" >&2; exit 2 ;;
esac
