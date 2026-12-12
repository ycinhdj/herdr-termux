#!/usr/bin/env bash
# Fetch upstream herdr's release (v*) and preview (preview-*) tags into
# refs/upstream-tags/, a private namespace that is never pushed, so upstream's
# tags do not pile up in this repository.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
git remote get-url upstream >/dev/null 2>&1 \
  || git remote add upstream https://github.com/herdrdev/herdr.git
git fetch --quiet --no-tags upstream \
  '+refs/tags/v*:refs/upstream-tags/v*' \
  '+refs/tags/preview-*:refs/upstream-tags/preview-*'
