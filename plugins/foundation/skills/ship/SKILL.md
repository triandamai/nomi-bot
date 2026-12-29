---
name: ship
description: How work gets from an idea to a release, covering the base branch, branch names, commits, pull requests, failing CI, cutting a staging branch and tagging a release. Use when starting a branch, committing, opening or updating a pull request, or releasing.
---

# Ship

Commit, push and tag only when the owner asks. Asked to push means: commit, push, and open or update the pull request.

## Start
1. `scripts/pr-base.sh` prints the staging branch in use, for example `staging/0.1.10`. If there is none, it says how to create one.
2. `git fetch origin`, then branch from it: `git switch --no-track -c feat/short-name origin/staging/0.1.10`. Use `fix/…` for a fix.
3. Keep related work in one pull request. Don't stack branches on each other.

## Commit
- Conventional Commits: `feat(orders): add refunds`. Say what changed for the person using it.
- Never credit an AI tool, in commits, pull requests, comments, tags or release notes. The commit hook removes such lines and CI rejects them.
- Tests first, and run them after the last edit.

## Open the pull request
- Target the branch from `scripts/pr-base.sh`. CI rejects any other. The `main-target` and `release-target` labels are for the owner's exceptions.
- A change to `backend/` together with `web/` or `apps/` needs the `backend-from-client` label from the backend owner. This includes a feature built or generated across all layers.
- For interface work, run `final-visual-gate` and include captures.
- Say what you tested and what you didn't.

## Keep CI green
Read the failing log, find the cause and fix it there. Never skip a test, loosen a check or rerun until it passes.

## Release

| Step | How | Result |
|---|---|---|
| New staging branch | `scripts/cut-staging.sh`, or with a version such as `0.2.0` | `staging/X.Y.Z` on origin |
| Try it | Tag `vX.Y.Z-stagingN` on the staging branch | Deploys to staging |
| Release | Merge the staging branch into `main` with a pull request, then tag `vX.Y.Z` | Deploys to production |
| Apps | Tag `apps-vX.Y.Z` | Builds the apps and attaches them to a GitHub release |

- `staging/*` and `release/*` can be created but not pushed to afterwards. They change only through pull requests.
- Tags deploy. Show the owner the exact tag and commit, and wait for a yes before pushing one.
- What has no secrets yet is skipped without failing. Read the notes on the run before saying something is live. `docs/deploying.md` lists the secrets.
