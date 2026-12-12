#!/usr/bin/env bash
# Package a built herdr binary for Termux:
#   <outdir>/herdr_<version>_<arch>.deb    installs to $PREFIX/bin/herdr, owned by dpkg
#   <outdir>/herdr-android-<arch>.tar.xz   the bare binary plus LICENSE, for manual installs
#
#   scripts/termux/package.sh <binary> <termux arch> <deb version> <outdir>
#
# <termux arch> is dpkg's name (aarch64, arm, x86_64, i686). <deb version> is
# e.g. 0.9.5-2 (stable) or 0.9.5+preview.20261205.47171967debc-2 (preview).
# Runs on the CI runner (Ubuntu) and on Termux; needs dpkg-deb and xz.
set -euo pipefail

[ $# -eq 4 ] || { echo "usage: $0 <binary> <arch> <deb version> <outdir>" >&2; exit 2; }
bin=$1 arch=$2 version=$3 out=$4
case "$arch" in aarch64 | arm | x86_64 | i686) ;; *) echo "unknown termux arch: $arch" >&2; exit 2 ;; esac

root=$(cd "$(dirname "$0")/../.." && pwd)
# Termux's prefix is fixed at build time of the Termux app itself, so packages
# always install under it (also what Termux's own packages do).
prefix=data/data/com.termux/files/usr
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# --- .deb ---
pkg="$work/deb"
install -Dm755 "$bin" "$pkg/$prefix/bin/herdr"
install -Dm644 "$root/LICENSE" "$pkg/$prefix/share/doc/herdr/copyright"
mkdir -p "$pkg/DEBIAN"
size=$(du -sk "$pkg/$prefix" | cut -f1)
cat > "$pkg/DEBIAN/control" <<EOF
Package: herdr
Version: $version
Architecture: $arch
Maintainer: herdr-termux <https://github.com/ycinhdj/herdr-termux>
Installed-Size: $size
Homepage: https://github.com/ycinhdj/herdr-termux
Description: terminal workspace manager for AI coding agents (Termux port)
 Unofficial Termux build of herdr (https://herdr.dev), not supported upstream.
EOF
chmod -R u=rwX,go=rX "$pkg"   # independent of the caller's umask
# xz: understood by every Termux dpkg (Ubuntu's dpkg-deb defaults to zstd).
dpkg-deb --root-owner-group -Zxz --build "$pkg" "$out/herdr_${version}_${arch}.deb" >/dev/null

# --- tarball ---
dir="$work/herdr-android-$arch"
install -Dm755 "$bin" "$dir/herdr"
install -Dm644 "$root/LICENSE" "$dir/LICENSE"
chmod -R u=rwX,go=rX "$dir"
tar -C "$work" --owner=0 --group=0 --numeric-owner -cJf "$out/herdr-android-$arch.tar.xz" "herdr-android-$arch"

ls -l "$out/herdr_${version}_${arch}.deb" "$out/herdr-android-$arch.tar.xz"
