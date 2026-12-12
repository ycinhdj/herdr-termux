#!/data/data/com.termux/files/usr/bin/bash
# Bring the checked-out channel branch up to date with upstream by hand (the
# termux-sync workflow does the same daily), then build and install.
#
#   scripts/termux/sync.sh            # on termux:         merge newest upstream release
#   scripts/termux/sync.sh            # on termux-preview: merge termux + newest upstream preview
#   scripts/termux/sync.sh --push     # ...then push the branch
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"

branch=$(git branch --show-current)
case "$branch" in
  termux) channel=stable ;;
  termux-preview) channel=preview ;;
  *) echo "check out termux or termux-preview first" >&2; exit 1 ;;
esac
[ -z "$(git status --porcelain)" ] || { echo "working tree is not clean" >&2; exit 1; }

bash scripts/termux/fetch-upstream.sh
git fetch --quiet origin

if [ "$channel" = preview ] && ! git merge-base --is-ancestor origin/termux HEAD; then
  echo ">> merging termux port changes"
  git merge --no-ff -m "Merge termux into termux-preview" origin/termux
fi

latest=$(bash scripts/termux/upstream-base.sh "$channel" --latest)
echo ">> $channel: on $(bash scripts/termux/upstream-base.sh "$channel" HEAD), newest upstream is $latest"
if ! bash scripts/termux/merge-upstream.sh "refs/upstream-tags/$latest" "$latest"; then
  echo ">> resolve the conflicts above, \`git commit\`, then rerun" >&2
  exit 1
fi

if ! bash scripts/termux/check-cfg.sh; then
  echo ">> widen the gates above (or allowlist them), commit, then rerun" >&2
  exit 1
fi
bash scripts/termux/build.sh --install

if [ "${1:-}" = "--push" ]; then
  git push origin "$branch"
  echo ">> pushed; CI publishes the release for the new upstream base"
fi
