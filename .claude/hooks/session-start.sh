#!/usr/bin/env bash
# Turns the git hooks on and tells the session which branch to work from.
set -euo pipefail
cd "${CLAUDE_PROJECT_DIR:-.}"

if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  current="$(git config --get core.hooksPath || true)"
  [ "$current" = ".githooks" ] || git config core.hooksPath .githooks
fi

echo "Git rule: never add AI attribution to commits, trailers, PR titles or PR bodies (.githooks/commit-msg is active)."
staging="$(scripts/pr-base.sh --offline 2>/dev/null || true)"
if [ -n "$staging" ]; then
  echo "PR rule: branch from and open PRs into the newest staging branch, $staging as of the last fetch. Run scripts/pr-base.sh before you branch or open a PR."
else
  echo "PR rule: PRs go into the newest staging branch, and none has been fetched yet. Run git fetch, or create one with scripts/cut-staging.sh."
fi
echo "Interface work: read DESIGN.md first, and run the final-visual-gate skill before finishing."
