#!/data/data/com.termux/files/usr/bin/bash
# Build a fake Android NDK layout out of symlinks into Termux's own bionic sysroot
# (ndk-sysroot + libc++), so libghostty-vt's pkg/android-ndk helper can find it.
# Usage: ndk-shim.sh [dest]   -> prints the path to export as ANDROID_NDK_HOME
set -euo pipefail
: "${PREFIX:?not running in Termux}"
DEST=${1:-$HOME/.local/opt/termux-ndk-shim}
TRIPLE=aarch64-linux-android
# pkg/android-ndk hardcodes host tag linux-x86_64; the name is all that matters.
SYS=$DEST/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr
mkdir -p "$SYS/include" "$SYS/lib/$TRIPLE"
for e in "$PREFIX"/include/*; do ln -sfn "$e" "$SYS/include/$(basename "$e")"; done
# crt_dir (per-API) needs the crt objects plus link-time libc/libm/libdl, which on a
# device live in /system/lib64 rather than in Termux's prefix.
for api in $(seq 21 36); do
  d="$SYS/lib/$TRIPLE/$api"
  [ -L "$d" ] && rm "$d"
  mkdir -p "$d"
  for o in "$PREFIX"/lib/crt*.o; do ln -sfn "$o" "$d/$(basename "$o")"; done
  for l in c m dl log; do ln -sfn "/system/lib64/lib$l.so" "$d/lib$l.so"; done
done
for l in c m dl log; do ln -sfn "/system/lib64/lib$l.so" "$SYS/lib/$TRIPLE/lib$l.so"; done
echo "$DEST"
