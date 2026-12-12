#!/data/data/com.termux/files/usr/bin/bash
# Build herdr natively in Termux (aarch64 Android / bionic).
#
#   scripts/termux/build.sh            # build target/release/herdr
#   scripts/termux/build.sh --install  # ...and copy it to $PREFIX/bin/herdr
#
# What it handles (see scripts/termux/README.md for the why):
#   1. Zig 0.16.0: Termux ships 0.17.x (wrong version, and its `zig build` crashes),
#      so the official static tarball is fetched, checksum-verified, and patched
#      so its build runner does not linkat() O_TMPFILE fds (SELinux denies it).
#   2. A fake Android NDK layout made of symlinks into Termux's own sysroot.
#   3. Zig package deps prefetched with curl: static Zig cannot resolve DNS on
#      Android (no /etc/resolv.conf), so `zig build` cannot download them itself.
set -euo pipefail
: "${PREFIX:?run this inside Termux}"

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
OPT=${HERDR_TERMUX_OPT:-$HOME/.local/opt}
ZIG_VERSION=0.16.0
ZIG_DIR=$OPT/zig-aarch64-linux-$ZIG_VERSION
ZIG=$ZIG_DIR/zig
NDK=$OPT/termux-ndk-shim

need() { command -v "$1" >/dev/null || { echo "missing $1: pkg install $2" >&2; exit 1; }; }
need cargo rust; need curl curl; need python python; need patch patch

# --- 1. Zig 0.16.0 --------------------------------------------------------------
if [ ! -x "$ZIG" ]; then
  echo ">> fetching Zig $ZIG_VERSION"
  dl=$(mktemp -d)
  curl -fsSL https://ziglang.org/download/index.json -o "$dl/index.json"
  read -r url sha < <(python -I -c 'import json,sys
d=json.load(open(sys.argv[1]))[sys.argv[2]]["aarch64-linux"];print(d["tarball"],d["shasum"])' \
    "$dl/index.json" "$ZIG_VERSION")
  curl -fsSL "$url" -o "$dl/zig.tar.xz"
  echo "$sha  $dl/zig.tar.xz" | sha256sum -c -
  mkdir -p "$OPT"
  tar -xJf "$dl/zig.tar.xz" -C "$OPT"
  rm -f "$dl/zig.tar.xz" "$dl/index.json"; rmdir "$dl"
fi
if ! grep -q 'abi.isAndroid() and !options.replace' "$ZIG_DIR/lib/std/Io/Threaded.zig"; then
  echo ">> patching Zig std (no O_TMPFILE on Android)"
  patch -d "$ZIG_DIR" -p1 < "$HERE/zig-0.16.0-android-no-tmpfile.patch"
fi
[ "$("$ZIG" version)" = "$ZIG_VERSION" ]

# --- 2. NDK shim ----------------------------------------------------------------
bash "$HERE/ndk-shim.sh" "$NDK" >/dev/null
export ZIG ANDROID_NDK_HOME=$NDK

# --- 3. Prefetch Zig package deps -----------------------------------------------
# Run the same zig build herdr's build.rs runs; whenever it fails on a URL it
# could not resolve, download that URL with curl and hand it to `zig fetch`.
VT=$ROOT/vendor/libghostty-vt
deps=$(mktemp -d)
for _ in $(seq 1 40); do
  if out=$(cd "$VT" && "$ZIG" build --prefix "$deps/out" -Demit-lib-vt \
      -Doptimize=ReleaseFast -Dtarget=aarch64-linux-android \
      -Dversion-string="$(cat VERSION)" -Demit-xcframework=false 2>&1); then
    break
  fi
  url=$(grep -A1 -E 'NameServerFailure|unable to connect' <<<"$out" | grep -oE 'https://[^"]+' | head -1 || true)
  if [ -z "$url" ]; then echo "$out" | tail -40 >&2; exit 1; fi
  echo ">> prefetch $url"
  curl -fsSL "$url" -o "$deps/$(basename "$url")"
  "$ZIG" fetch "$deps/$(basename "$url")" >/dev/null
done
rm -rf "${deps:?}"

# --- 4. Cargo ---------------------------------------------------------------------
cd "$ROOT"
cargo build --release
echo ">> built $ROOT/target/release/herdr ($("$ROOT/target/release/herdr" --version))"

if [ "${1:-}" = "--install" ]; then
  install -m 755 "$ROOT/target/release/herdr" "$PREFIX/bin/herdr"
  echo ">> installed $PREFIX/bin/herdr"
fi
