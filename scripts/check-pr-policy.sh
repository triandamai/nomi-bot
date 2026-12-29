#!/usr/bin/env bash
# The rules a pull request must follow. CI passes the branch names and labels in the environment.
#   check-pr-policy.sh base       BASE_REF, HEAD_REF, LABELS (comma-separated)
#   check-pr-policy.sh boundary   HEAD_REF, LABELS, and the changed paths on stdin
set -euo pipefail

has_label() {
  [[ ",${LABELS:-}," == *",$1,"* ]]
}

is_promotion() {
  [[ "$HEAD_REF" =~ ^(staging|release)/[0-9]+\.[0-9]+\.[0-9]+$ ]]
}

check_base() {
  if is_promotion; then
    echo "$HEAD_REF is being promoted to $BASE_REF."
    return
  fi
  if has_label main-target || has_label release-target; then
    echo "A label allows this pull request to target $BASE_REF."
    return
  fi
  local expected
  expected="$("$(dirname "$0")/pr-base.sh")"
  if [ "$BASE_REF" != "$expected" ]; then
    echo "::error::This pull request targets '$BASE_REF', but the staging branch in use is '$expected'. Change the base branch, or add the 'main-target' or 'release-target' label if this is intentional."
    exit 1
  fi
  echo "Targets $expected."
}

check_boundary() {
  local changed backend
  changed="$(cat)"
  if is_promotion; then
    echo "$HEAD_REF is being promoted."
    return
  fi
  if has_label backend-from-client; then
    echo "The 'backend-from-client' label allows backend changes here."
    return
  fi
  if ! grep -Eq '^(web|apps)/' <<< "$changed"; then
    echo "No changes in web/ or apps/."
    return
  fi
  backend="$(grep '^backend/' <<< "$changed" || true)"
  if [ -n "$backend" ]; then
    echo "::error::This pull request changes web/ or apps/ and also backend/. Record what the API needs in a BACKEND_TODO.md instead, or ask the backend owner for the 'backend-from-client' label."
    printf '%s\n' "$backend"
    exit 1
  fi
  echo "The backend is untouched."
}

case "${1:-}" in
  base) check_base ;;
  boundary) check_boundary ;;
  *) echo "usage: $0 base|boundary" >&2; exit 2 ;;
esac
