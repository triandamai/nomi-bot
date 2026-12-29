# Foundation Step 1: Repo and Rules Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A new repo whose branch flow, commit rules, design rules and skills work and are tested, before any product code exists.

**Architecture:** Policy lives in small bash scripts that both git hooks and GitHub workflows call, so it can be tested locally. Rules and skills live once in `plugins/foundation/`; `.claude/` and `.agents/` link to them.

**Tech Stack:** Bash, Node 22+ (`node --test`, no dependencies), GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-26-app-foundation-design.md`, sections 3, 10, 11 and 12 (step 1)

## Global Constraints

- New repo at `/Users/triandamai/Projects/app-foundation`. Nomi (`/Users/triandamai/Projects/nomi-v2-local`, called `$NOMI` below) is read, never changed.
- Placeholder name `foundation`, package `app.foundation`.
- Conventional Commits, no AI attribution anywhere.
- Scripts must run on macOS bash 3.2 and Ubuntu: no `mapfile`, no `${x,,}`, no GNU-only flags.
- Nothing in the repo mentions Nomi, Sora, Koda, crew, Kru, mascot or Aura, except files under `docs/superpowers/`.
- Only skills written for Nomi are copied. Third-party ones are listed, not included.
- Creating the GitHub repo or pushing needs the owner's yes at that moment (Task 6).

## Review Focus

1. No staging branch exists yet (a new clone): `pr-base.sh` explains how to make one, rather than failing silently. Task 2.
2. `staging/0.1.9` and `staging/0.1.10`: the newest is `0.1.10`, by version and not by alphabet. Task 2.
3. A commit about Claude as a product (`feat: add Claude provider`) is kept; only attribution is removed. Task 1.
4. A skill link broken by checkout or by the plugin being copied elsewhere: the test fails and names the link. Task 3.
5. A branch touching `web/` and `backend/` with the override label passes, and without it fails naming the files. Task 4.

## Files

| Path | Responsibility |
|---|---|
| `scripts/check-no-ai-attribution.sh` | Strip or detect attribution |
| `scripts/pr-base.sh`, `scripts/cut-staging.sh` | Find or create the staging branch |
| `scripts/check-pr-policy.sh` | Base branch and backend boundary rules |
| `.githooks/commit-msg`, `.githooks/pre-push` | Local enforcement |
| `.github/workflows/{pr-policy,no-ai-attribution,repo}.yml` | CI enforcement |
| `plugins/foundation/{.claude-plugin/plugin.json,rules/,skills/}` | Source of rules and skills |
| `.claude-plugin/marketplace.json` | Lets other repos install the plugin |
| `.claude/settings.json`, `.claude/hooks/session-start.sh` | Session setup |
| `AGENTS.md`, `CLAUDE.md`, `DESIGN.md`, `README.md` | Entry points |
| `tests/*.test.mjs`, `tests/helpers.mjs` | Tests for all of the above |

---

### Task 1: Repo and commit rules

**Files:** Create `.gitignore`, `README.md`, `package.json`, `scripts/check-no-ai-attribution.sh`, `.githooks/commit-msg`, `tests/helpers.mjs`; Test `tests/attribution.test.mjs`

**Interfaces:**
- Produces: `check-no-ai-attribution.sh --strip <file> | --check <file|->` (exit 0 clean, 1 found, 2 usage). `npm test` runs `node --test tests/`. `helpers.mjs` exports `run(cmd, args, {cwd, input, env}) -> {code, stdout, stderr}` and `tempRepo() -> {dir, git(...args), cleanup()}`, a clone with a bare `origin` and this repo's `scripts/` and `.githooks/` copied in.

- [ ] **Step 1:** `git init -b main` in the new folder. Copy the spec and this plan into `docs/superpowers/`. `package.json`: private, `"type": "module"`, `"engines": {"node": ">=22"}`, the `test` script, no dependencies. `.gitignore` covers build output for Rust, Gradle, Xcode and Node, `.DS_Store`, `.env`, `local.properties`, and signing files: `*.jks`, `*.keystore`, `*.p12`, `*.mobileprovision`.
- [ ] **Step 2: Failing tests**

```js
strip('feat: x\n\nCo-Authored-By: Claude <a@b.c>\n') === 'feat: x\n'
strip('feat(models): add Claude provider\n') === 'feat(models): add Claude provider\n'
strip('fix: y\n\nCo-Authored-By: Ana <ana@example.com>\n')   // unchanged
check('Generated with Claude Code').code === 1
check('docs: explain retries').code === 0
// in tempRepo with core.hooksPath=.githooks:
// committing with the Claude trailer leaves a log message without it
```

- [ ] **Step 3:** `npm test`. Expected: FAIL, script not found.
- [ ] **Step 4:** Copy the script and `commit-msg` hook from `$NOMI` unchanged; mark both executable.
- [ ] **Step 5:** `npm test`. Expected: PASS.
- [ ] **Step 6:** Commit `chore: start repo with commit rules`.

### Task 2: Branch flow

**Files:** Create `scripts/pr-base.sh`, `scripts/cut-staging.sh`, `.githooks/pre-push`; Test `tests/branches.test.mjs`

**Interfaces:**
- Consumes: `tempRepo()`, `run()`.
- Produces: `pr-base.sh [--offline]` prints e.g. `staging/0.1.10`, exit 1 if none. `cut-staging.sh [X.Y.Z] [--dry-run]` creates and pushes `staging/X.Y.Z`; without a version it raises the patch number of the newest one, or starts at `0.1.0`. It branches from the newest staging, or `origin/main` if none.

- [ ] **Step 1: Failing tests**

```js
// origin has staging/0.1.9, staging/0.1.10, staging/old
prBase().stdout.trim() === 'staging/0.1.10'
// origin has no staging branch
prBase().code === 1 && /scripts\/cut-staging\.sh/.test(prBase().stderr)
cut('--dry-run').stdout.trim() === 'staging/0.1.11'    // nothing created on origin
cut('0.2.0').code === 0                                // origin now has staging/0.2.0
cut('0.1.10').code === 1                               // already exists
cut('v1').code === 2                                   // not X.Y.Z
// pre-push hook
push('HEAD:staging/0.1.10').code !== 0                 // update of an existing staging branch
push('HEAD:release/0.1.10').code !== 0                 // same, when it exists
push('HEAD:staging/0.3.0').code === 0                  // creating a new one is allowed
push(':staging/0.1.9').code !== 0                      // deleting is blocked
push('HEAD:feat/x').code === 0
```

- [ ] **Step 2:** `npm test`. Expected: FAIL.
- [ ] **Step 3:** Copy `pr-base.sh` from `$NOMI/.github/scripts/`, pointing its error at `scripts/cut-staging.sh`. Write `cut-staging.sh`. Adapt `pre-push`: Nomi blocks every push to these branches because Desk creates them; here, allow it only when the remote sha is all zeros and the local sha is not.
- [ ] **Step 4:** `npm test`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(repo): add staging branch scripts and push guard`.

### Task 3: Rules, skills and plugin

**Files:** Create `plugins/foundation/**`, `.claude-plugin/marketplace.json`, links in `.claude/{rules,skills}` and `.agents/{rules,skills}`, `docs/third-party-skills.md`; Test `tests/plugin.test.mjs`

**Interfaces:**
- Produces rules: `strict-tdd-no-test-bypass`, `no-raw-error-codes`, `mobile-adaptive-components`, `4px-spacing-grid`, `final-visual-gate`, `design-taste`, `one-design-system`, `client-backend-boundary`, `workers-compatible`.
- Produces skills: `design-taste`, `attention-to-detail`, `product-design-rules`, `final-visual-gate`, `ship`.

- [ ] **Step 1: Failing tests**

```js
// every rule and skill named above exists; SKILL.md has `name` equal to its folder, and a `description`
// every entry in .claude/{rules,skills} and .agents/{rules,skills} is a relative symlink that resolves
//   inside plugins/foundation/, and every plugin rule and skill is linked from both places
// no file outside docs/superpowers/ matches /\b(nomi|sora|koda|crew|kru|mascot|aura)\b/i or `--nv-`
// (this test file exempts itself)
// every relative path or repo path quoted in a rule or skill exists, or is listed in
//   PLANNED = ['web/', 'apps/', 'backend/', 'sdk/', 'proto/']  (prefix match)
// plugin.json and marketplace.json parse; the marketplace entry's source is ./plugins/foundation
```

- [ ] **Step 2:** `npm test`. Expected: FAIL.
- [ ] **Step 3: Port the rules** from `$NOMI/.claude/rules/`, keeping each requirement and changing only names and paths: `frontend-new/` → `web/`, `--nv-` → `--ui-`. Specific changes:
  - `design-taste` drops the crew, mascot and logo lines and gains the minimal-taste list from `$NOMI/AGENTS.md`: three text sizes (12/14/18px), one sans typeface, nothing bolder than 500, one icon set, no eyebrows, no `·` or arrows in copy.
  - `one-design-system`: use only `web/src/lib/ui` and `apps/shared/designsystem`.
  - `mobile-adaptive-components` and `4px-spacing-grid` each gain a Compose paragraph with the same numbers in `dp`.
  - `client-backend-boundary` comes from the AGENTS.md section, covering `web/` and `apps/`; missing API needs go in `BACKEND_TODO.md`; label `backend-from-client`.
  - `workers-compatible` comes from the AGENTS.md Cloudflare section: no runtime `node:fs`, no unbounded backend calls during page open.
- [ ] **Step 4: Port the skills** the same way. In each, remove sections that only concern chat, crew or brand. Write `ship`: find the base, branch as `feat/…` or `fix/…`, commit, open the PR, fix CI at its cause, cut staging, and tag (`vX.Y.Z-stagingN`, `vX.Y.Z`, `apps-vX.Y.Z`).
- [ ] **Step 5:** Write `docs/third-party-skills.md`: the author groups named in `$NOMI/AGENTS.md` (Interfaces.dev, Emil Kowalski, Taste Skill, REA-Web), the skills in each, and that their licences must be checked before copying.
- [ ] **Step 6:** `npm test`. Expected: PASS. Then `claude plugin validate plugins/foundation`. Expected: valid.
- [ ] **Step 7:** Commit `feat(plugin): add design, testing and shipping rules`.

### Task 4: PR policy in CI

**Files:** Create `scripts/check-pr-policy.sh`, `.github/CODEOWNERS`, `.github/workflows/{pr-policy,no-ai-attribution,repo}.yml`; Test `tests/pr-policy.test.mjs`

**Interfaces:**
- Consumes: `pr-base.sh`, `check-no-ai-attribution.sh`.
- Produces: `check-pr-policy.sh base` reads env `BASE_REF`, `HEAD_REF`, `LABELS` (comma-separated). `check-pr-policy.sh boundary` reads `HEAD_REF`, `LABELS`, and changed paths on stdin. Exit 0 pass, 1 with a `::error::` line.

- [ ] **Step 1: Failing tests** (newest staging is `staging/0.1.10`)

```js
base({BASE_REF:'staging/0.1.10', HEAD_REF:'feat/x'}).code === 0
base({BASE_REF:'main', HEAD_REF:'feat/x'}).code === 1           // message names staging/0.1.10
base({BASE_REF:'staging/0.1.9', HEAD_REF:'feat/x'}).code === 1
base({BASE_REF:'main', HEAD_REF:'release/0.1.10'}).code === 0
base({BASE_REF:'main', HEAD_REF:'feat/x', LABELS:'main-target'}).code === 0
boundary('web/a.ts\n').code === 0
boundary('backend/a.rs\nsdk/b.rs\n').code === 0
boundary('web/a.ts\nbackend/b.rs\n').code === 1                 // output lists backend/b.rs
boundary('apps/a.kt\nbackend/b.rs\n').code === 1
boundary('web/a.ts\nbackend/b.rs\n', {LABELS:'backend-from-client'}).code === 0
boundary('webhooks/a.ts\nbackend/b.rs\n').code === 0            // prefix must be a whole folder
```

- [ ] **Step 2:** `npm test`. Expected: FAIL.
- [ ] **Step 3:** Move the logic out of `$NOMI/.github/workflows/pr-policy.yml` into the script; the workflow only sets env and calls it. Pass PR titles, labels and branch names through `env`, never inside `run:` text. `repo.yml` runs `npm test` on every PR and on pushes to `main`, `staging/**` and `release/**`. CODEOWNERS: `/backend/ @triandamai`.
- [ ] **Step 4:** `npm test`, and `actionlint` if installed. Expected: PASS.
- [ ] **Step 5:** Commit `ci: enforce base branch, client boundary and attribution`.

**Known effect:** a generated feature with `--ui` touches `backend/` and `apps/` in one PR, so it needs the `backend-from-client` label. The `ship` skill says so.

### Task 5: Entry points

**Files:** Create `AGENTS.md`, `CLAUDE.md`, `DESIGN.md`, `.claude/settings.json`, `.claude/hooks/session-start.sh`; Modify `README.md`; Test `tests/entrypoints.test.mjs`

- [ ] **Step 1: Failing tests**

```js
readFile('CLAUDE.md').trim() === '@AGENTS.md'
// AGENTS.md links every rule in plugins/foundation/rules, and is under 120 lines
// settings.json: attribution commit and pr are '', includeCoAuthoredBy is false
// session-start.sh in tempRepo: exits 0, sets core.hooksPath to .githooks, prints the current staging
//   branch; with no staging branch it still exits 0 and prints how to create one
```

- [ ] **Step 2:** `npm test`. Expected: FAIL.
- [ ] **Step 3:** Write them. AGENTS.md: repo map, the rules with links, commands. DESIGN.md: port `$NOMI/DESIGN.md` without crew, mascot and brand parts. The design-guard hook is not ported here; it checks web components and arrives with step 5 of the spec.
- [ ] **Step 4:** `npm test`. Expected: PASS, including Task 3's banned-word test over the new files.
- [ ] **Step 5:** Commit `docs: add agent and design guides`.

### Task 6: Prove it on GitHub

- [ ] **Step 1:** Ask the owner for a yes to create a **private** repo `triandamai/app-foundation` and push. Without it, stop here and report steps 2 to 4 as not done.
- [ ] **Step 2:** Create it, push `main`, run `scripts/cut-staging.sh`. Expected: `staging/0.1.0` on GitHub.
- [ ] **Step 3:** Open a small PR into `staging/0.1.0`. Expected: all checks pass.
- [ ] **Step 4:** Open one into `main`. Expected: `PR policy` fails and names `staging/0.1.0`. Close it and delete its branch.

**Done when** step 3 passes and step 4 fails as described.
