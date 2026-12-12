#!/usr/bin/env bash
# Merge an upstream ref into the current branch, keeping this fork's .github.
#
#   merge-upstream.sh <ref> <label>
#
# A real merge keeps upstream history, so the branch shares ancestry with
# upstream and GitHub's ahead/behind counts stay truthful. .github is owned by
# this fork (its CI, issue templates, README); upstream's is dropped, which also
# keeps the merged tree's workflow files unchanged so GitHub's built-in token may
# push it.
#
# Exit 0: merged and committed (or already up to date).
# Exit 1: conflicts left in the index; resolve, then `git commit`.
set -euo pipefail
ref=$1 label=$2
cd "$(git rev-parse --show-toplevel)"

if git merge-base --is-ancestor "$ref" HEAD; then
  echo "already contains upstream $label"
  exit 0
fi

branch=$(git branch --show-current)
msg="Merge upstream $label into $branch"
git merge --no-ff --no-commit -m "$msg" "$ref" >/dev/null 2>&1 || true
if ! git rev-parse -q --verify MERGE_HEAD >/dev/null; then
  echo "git merge of $ref did not start (dirty tree?)" >&2
  exit 2
fi

git rm -rq --cached --ignore-unmatch -- .github
git checkout HEAD -- .github
git clean -fdq -- .github

conflicts=$(git diff --name-only --diff-filter=U)
if [ -n "$conflicts" ]; then
  echo "conflicts merging upstream $label:" >&2
  echo "$conflicts" >&2
  exit 1
fi
git commit -q --no-edit
echo "merged upstream $label"
