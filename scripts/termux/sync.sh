#!/data/data/com.termux/files/usr/bin/bash
# Import the newest upstream herdr release onto the termux branch, check the cfg
# gates, rebuild and install. Pushes only with --push.
#
#   scripts/termux/sync.sh           # import + build + install locally
#   scripts/termux/sync.sh --push    # ...then push termux to origin
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"

[ "$(git branch --show-current)" = termux ] || { echo "switch to the termux branch first" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "working tree is not clean" >&2; exit 1; }
git remote get-url upstream >/dev/null 2>&1 || git remote add upstream https://github.com/herdrdev/herdr.git
# Release tags only; upstream's preview-* tags stay out of this repo.
git fetch --quiet --no-tags upstream '+refs/tags/v*:refs/tags/v*'

base=$(cat scripts/termux/UPSTREAM_BASE)
latest=$(git tag -l 'v*' | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -1)
if [ "$(printf '%s\n%s\n' "$base" "$latest" | sort -V | tail -1)" = "$base" ]; then
  echo "already on the latest upstream release ($base)"; exit 0
fi

echo ">> importing upstream $latest (was $base)"
if ! scripts/termux/import-upstream.sh "$base" "$latest" "$latest"; then
  echo ">> resolve the conflicts above, then: git add -A && git commit && rerun build.sh" >&2
  exit 1
fi

if ! scripts/termux/check-cfg.sh; then
  echo ">> widen the gates above (or allowlist them), commit, then rerun build.sh" >&2
  exit 1
fi
scripts/termux/build.sh --install

if [ "${1:-}" = "--push" ]; then
  git push origin termux
  echo ">> pushed; tag a release with: git tag termux-$latest-1 && git push origin termux-$latest-1"
fi
