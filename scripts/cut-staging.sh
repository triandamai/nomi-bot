#!/usr/bin/env bash
# Creates the next staging/X.Y.Z branch on origin, from the newest one or from main.
set -euo pipefail

usage() {
  echo "usage: scripts/cut-staging.sh [X.Y.Z] [--dry-run]" >&2
  exit 2
}

version=""
dry_run=false
for arg in "$@"; do
  if [ "$arg" = "--dry-run" ]; then
    dry_run=true
  elif [ -z "$version" ] && [[ "$arg" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
    version="$arg"
  else
    usage
  fi
done

status=0
newest="$("$(dirname "$0")/pr-base.sh" 2>/dev/null)" || status=$?
# pr-base.sh answers 1 when there is no staging branch. Anything else means origin could not be read.
if [ "$status" -gt 1 ]; then
  echo "Couldn't read the branches on origin. Check your connection and access, then try again." >&2
  exit 1
fi

if [ -z "$version" ]; then
  if [ -n "$newest" ]; then
    current="${newest#staging/}"
    version="${current%.*}.$((10#${current##*.} + 1))"
  else
    version="0.1.0"
  fi
fi

branch="staging/$version"
base="${newest:-main}"

if [ -n "$(git ls-remote --heads origin "refs/heads/$branch")" ]; then
  echo "$branch already exists on origin." >&2
  exit 1
fi

if [ "$dry_run" = true ]; then
  echo "$branch"
  exit 0
fi

git fetch --quiet origin "refs/heads/$base:refs/remotes/origin/$base"
git push --quiet origin "refs/remotes/origin/$base:refs/heads/$branch"
echo "$branch"
