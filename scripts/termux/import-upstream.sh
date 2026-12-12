#!/usr/bin/env bash
# Import an upstream herdr release onto the current branch as one commit.
#
#   import-upstream.sh <old-upstream-ref> <new-upstream-ref> <new-tag>
#
# Applies `git diff old new` with a 3-way fallback, excluding .github: this fork
# owns .github (its own CI, issue templates, README) and drops upstream's CI and
# contributor governance. Leaving it out also means the commit can be pushed with
# GitHub's built-in token, which may not touch workflow files. On conflict it exits 1 with the conflicted paths printed and
# left in the index for resolution.
set -euo pipefail
old=$1 new=$2 tag=$3
cd "$(git rev-parse --show-toplevel)"

patch=$(mktemp)
log=$(mktemp)
trap 'rm -f "$patch" "$log"' EXIT
git diff --binary --no-renames "$old" "$new" -- . ':(exclude).github' > "$patch"

if [ -s "$patch" ] && ! git apply --3way --index --whitespace=nowarn "$patch" 2> "$log"; then
  grep -v -e '^Falling back' -e '^Applied patch' "$log" >&2 || true
  echo "conflicts importing upstream $tag:" >&2
  git diff --name-only --diff-filter=U >&2
  exit 1
fi

echo "$tag" > scripts/termux/UPSTREAM_BASE
git add scripts/termux/UPSTREAM_BASE
git commit -q -m "chore(termux): import upstream $tag" \
  -m "Upstream $(git rev-parse --short "$old^{commit}")..$(git rev-parse --short "$new^{commit}"), excluding .github (owned by this fork)."
echo "imported upstream $tag"
