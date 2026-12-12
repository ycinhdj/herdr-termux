#!/bin/sh
# Install herdr for Termux from the latest GitHub release.
#
#   curl -fsSL https://raw.githubusercontent.com/ycinhdj/herdr-termux/termux/scripts/termux/install.sh | sh
#
# Pin a release with HERDR_TERMUX_VERSION=termux-v0.9.5-1. Re-run to update.
set -eu

REPO=ycinhdj/herdr-termux
ASSET=herdr-android-aarch64

say() { printf 'herdr-termux: %s\n' "$*"; }
die() { say "$*" >&2; exit 1; }

[ -n "${PREFIX:-}" ] && [ -d "$PREFIX/bin" ] && [ -x /system/bin/linker64 ] \
  || die "this installer is for Termux on Android; elsewhere use https://herdr.dev/install.sh"
case "$(uname -m)" in
  aarch64 | arm64) ;;
  *) die "only aarch64 builds are published (this device is $(uname -m))" ;;
esac
command -v curl >/dev/null 2>&1 || die "curl is missing: pkg install curl"

if [ -n "${HERDR_TERMUX_VERSION:-}" ]; then
  url="https://github.com/$REPO/releases/download/$HERDR_TERMUX_VERSION"
else
  url="https://github.com/$REPO/releases/latest/download"
fi

tmp=$(mktemp -d "${TMPDIR:-$PREFIX/tmp}/herdr-install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT INT TERM

say "downloading ${HERDR_TERMUX_VERSION:-latest release}"
curl -fsSL "$url/$ASSET" -o "$tmp/$ASSET"
curl -fsSL "$url/$ASSET.sha256" -o "$tmp/$ASSET.sha256"
(cd "$tmp" && sha256sum -c "$ASSET.sha256" >/dev/null 2>&1) \
  || die "checksum mismatch; nothing was installed"

chmod 755 "$tmp/$ASSET"
mv -f "$tmp/$ASSET" "$PREFIX/bin/herdr"
say "installed $("$PREFIX/bin/herdr" --version) to $PREFIX/bin/herdr"
say "run 'herdr' to start; docs: https://herdr.dev/docs/quick-start/"
