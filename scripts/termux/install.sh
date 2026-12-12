#!/bin/sh
# Install herdr for Termux from the latest GitHub release, as a dpkg package
# (remove it with: pkg uninstall herdr).
#
#   curl -fsSL https://raw.githubusercontent.com/ycinhdj/herdr-termux/termux/scripts/termux/install.sh | sh
#
# Re-run to update. Options (environment variables):
#   HERDR_TERMUX_CHANNEL=preview   newest preview build instead of the stable release
#   HERDR_TERMUX_VERSION=<tag>     a specific release, e.g. termux-v0.9.5-1
set -eu

REPO=ycinhdj/herdr-termux

say() { printf 'herdr-termux: %s\n' "$*"; }
die() { say "$*" >&2; exit 1; }

[ -n "${PREFIX:-}" ] && [ -d "$PREFIX/bin" ] && [ -d /system/bin ] \
  || die "this installer is for Termux on Android; elsewhere use https://herdr.dev/install.sh"
command -v curl >/dev/null 2>&1 || die "curl is missing: pkg install curl"

# Termux's own architecture (what its packages are built for), which is also
# right for a 32-bit Termux on a 64-bit phone, where uname reports the kernel.
arch=$(dpkg --print-architecture 2>/dev/null || uname -m)
case "$arch" in
  aarch64 | arm64) arch=aarch64 linker=linker64 ;;
  arm | armv7l | armv8l) arch=arm linker=linker ;;
  x86_64 | amd64) arch=x86_64 linker=linker64 ;;
  i686 | i386) arch=i686 linker=linker ;;
  *) die "no build for this architecture ($arch)" ;;
esac
# 64-bit-only devices ship no 32-bit linker, and vice versa.
[ -e "/system/bin/$linker" ] || die "this device cannot run $arch programs (no /system/bin/$linker)"
command -v dpkg >/dev/null 2>&1 || die "dpkg is missing; this does not look like a Termux install"

channel=${HERDR_TERMUX_CHANNEL:-stable}
if [ -n "${HERDR_TERMUX_VERSION:-}" ]; then
  tag=$HERDR_TERMUX_VERSION
elif [ "$channel" = preview ]; then
  # Releases are listed newest first; previews are pre-releases, which
  # /releases/latest never returns.
  tag=$(curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=30" \
    | tr ',' '\n' | sed -n 's/.*"tag_name": *"\(termux-preview-[^"]*\)".*/\1/p' | head -n 1)
  [ -n "$tag" ] || die "no preview release has been published yet"
elif [ "$channel" = stable ]; then
  tag=""
else
  die "HERDR_TERMUX_CHANNEL must be stable or preview (got $channel)"
fi
if [ -n "$tag" ]; then
  url="https://github.com/$REPO/releases/download/$tag"
else
  url="https://github.com/$REPO/releases/latest/download"
fi

tmp=$(mktemp -d "${TMPDIR:-$PREFIX/tmp}/herdr-install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT INT TERM

say "downloading ${tag:-latest stable release} ($arch)"
if curl -fsSL "$url/SHA256SUMS" -o "$tmp/SHA256SUMS" 2>/dev/null; then
  # Releases ship one .deb per architecture, named herdr_<version>_<arch>.deb.
  deb=$(sed -n "s/^[0-9a-f]\{64\}  \(herdr_[^ /]*_$arch\.deb\)\$/\1/p" "$tmp/SHA256SUMS" | head -n 1)
  [ -n "$deb" ] || die "${tag:-the latest release} has no $arch package"
  curl -fsSL "$url/$deb" -o "$tmp/$deb" || die "download of $deb failed"
  (cd "$tmp" && grep "  $deb\$" SHA256SUMS | sha256sum -c - >/dev/null 2>&1) \
    || die "checksum mismatch; nothing was installed"
  dpkg -i "$tmp/$deb" >/dev/null || die "dpkg could not install $deb"
else
  # Releases before termux-v0.9.5-3 ship bare binaries with a .sha256 each.
  asset=herdr-android-$arch
  curl -fsSL "$url/$asset" -o "$tmp/$asset" \
    || die "${tag:-the latest release} has no $arch build ($asset)"
  curl -fsSL "$url/$asset.sha256" -o "$tmp/$asset.sha256"
  (cd "$tmp" && sha256sum -c "$asset.sha256" >/dev/null 2>&1) \
    || die "checksum mismatch; nothing was installed"
  chmod 755 "$tmp/$asset"
  # A bare binary must not sit under a dpkg record claiming another version.
  if dpkg -s herdr >/dev/null 2>&1; then dpkg -r herdr >/dev/null; fi
  mv -f "$tmp/$asset" "$PREFIX/bin/herdr"
fi
say "installed $("$PREFIX/bin/herdr" --version) to $PREFIX/bin/herdr"
say "run 'herdr' to start; docs: https://herdr.dev/docs/quick-start/"
