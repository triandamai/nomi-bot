#!/usr/bin/env bash
set -euo pipefail

if [ "${1:-}" = "--offline" ]; then
  branches="$(git for-each-ref --format='%(refname:lstrip=3)' 'refs/remotes/origin/staging/')"
else
  branches="$(git ls-remote --heads origin 'refs/heads/staging/*' | sed 's#.*refs/heads/##')"
fi

latest="$(printf '%s\n' "$branches" | grep -E '^staging/[0-9]+\.[0-9]+\.[0-9]+$' | sort -t/ -k2,2V | tail -1 || true)"

if [ -z "$latest" ]; then
  echo "No staging/X.Y.Z branch on origin. Create one with scripts/cut-staging.sh before opening a PR." >&2
  exit 1
fi
echo "$latest"
