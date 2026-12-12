#!/data/data/com.termux/files/usr/bin/bash
# Merge the newest upstream herdr release into the termux branch, check the cfg
# gates, rebuild and install. Pushes only with --push.
#
#   scripts/termux/sync.sh           # merge + build + install locally
#   scripts/termux/sync.sh --push    # ...then push termux to origin
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"

[ "$(git branch --show-current)" = termux ] || { echo "switch to the termux branch first" >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "working tree is not clean" >&2; exit 1; }
git remote get-url upstream >/dev/null 2>&1 || git remote add upstream https://github.com/herdrdev/herdr.git
git fetch --quiet --tags upstream

base=$(cat scripts/termux/UPSTREAM_BASE)
latest=$(git tag -l 'v*' | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -1)
if [ "$(printf '%s\n%s\n' "$base" "$latest" | sort -V | tail -1)" = "$base" ]; then
  echo "already on the latest upstream release ($base)"; exit 0
fi

echo ">> merging upstream $latest (was $base)"
git merge --no-ff --no-edit -m "chore(termux): merge upstream $latest" "$latest"
echo "$latest" > scripts/termux/UPSTREAM_BASE
git commit -q -am "chore(termux): track upstream $latest"

if ! scripts/termux/check-cfg.sh; then
  echo ">> widen the gates above (or allowlist them), commit, then rerun build.sh" >&2
  exit 1
fi
scripts/termux/build.sh --install

if [ "${1:-}" = "--push" ]; then
  git push origin termux
  echo ">> pushed; tag a release with: git tag termux-$latest-1 && git push origin termux-$latest-1"
fi
