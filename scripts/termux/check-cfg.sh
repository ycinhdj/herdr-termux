#!/usr/bin/env bash
# Fail when a `target_os = "linux"` gate does not also cover Android.
#
# Rust reports Termux as target_os = "android", so every linux gate upstream adds
# must be widened to any(target_os = "linux", target_os = "android"), or the code
# silently falls back to the stub platform (no /proc process detection). The same
# goes for Linux-only dependency tables in Cargo.toml (features they pull in). Gates
# that must stay linux-only are listed in cfg-allowlist.txt as "file<TAB>line".
set -euo pipefail
cd "$(dirname "$0")/../.."
allow=scripts/termux/cfg-allowlist.txt

bad=0
while IFS=: read -r file line text; do
  # rustfmt may split the any(...) list, so android can sit on the next line.
  next=$(sed -n "$((line + 1))p" "$file")
  if [[ $text == *'target_os = "android"'* || $next == *'target_os = "android"'* ]]; then
    continue
  fi
  trimmed=$(sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//' <<<"$text")
  if grep -qxF "$file"$'\t'"$trimmed" "$allow"; then
    continue
  fi
  echo "::error file=$file,line=$line::linux-only cfg gate not widened to android: $trimmed"
  bad=1
done < <(grep -rn 'target_os = "linux"' src crates --include='*.rs' --include=Cargo.toml; grep -n 'target_os = "linux"' Cargo.toml | sed 's/^/Cargo.toml:/')

if [ "$bad" = 0 ]; then
  echo "cfg gates ok: every linux gate covers android or is allowlisted"
fi
exit "$bad"
