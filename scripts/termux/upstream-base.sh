#!/usr/bin/env bash
# Upstream tags of a channel (run fetch-upstream.sh first).
#
#   upstream-base.sh <stable|preview> [rev]    newest upstream tag merged into rev (default HEAD)
#   upstream-base.sh <stable|preview> --latest newest upstream tag published
#
# stable = upstream releases (vX.Y.Z), preview = upstream previews (preview-*).
set -euo pipefail
channel=${1:?usage: upstream-base.sh <stable|preview> [rev|--latest]}
arg=${2:-HEAD}
case "$channel" in
  stable) glob='v*' re='^v[0-9]+\.[0-9]+\.[0-9]+$' ;;
  preview) glob='preview-*' re='^preview-' ;;
  *) echo "channel must be stable or preview" >&2; exit 2 ;;
esac

mapfile -t tags < <(git for-each-ref --format='%(refname:strip=2)' "refs/upstream-tags/$glob" \
  | { grep -E "$re" || true; } | sort -V -r)
[ "${#tags[@]}" -gt 0 ] || { echo "no upstream $channel tags; run fetch-upstream.sh" >&2; exit 1; }

if [ "$arg" = --latest ]; then
  echo "${tags[0]}"
  exit 0
fi
for tag in "${tags[@]}"; do
  if git merge-base --is-ancestor "refs/upstream-tags/$tag" "$arg"; then
    echo "$tag"
    exit 0
  fi
done
echo "no upstream $channel tag is merged into $arg" >&2
exit 1
