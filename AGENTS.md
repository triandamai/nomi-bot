# Agent Guide

NomiBot runs on the Foundation architecture: a Rust backend (`backend/`), offline-first Rust client SDK (`sdk/`), Compose Multiplatform mobile apps (`apps/`), SvelteKit web app on Cloudflare Workers (`web/`), local/self-hosted agent runtime & worker (`runtime/`), and native GPUI desktop app (`desktop/`). The Foundation design spec is in [docs/foundation-specs](docs/foundation-specs/specs/2026-12-26-app-foundation-design.md).

## How we work
- **One pull request into staging.** Branch from and target the branch printed by `scripts/pr-base.sh`. Keep related work together rather than stacking branches.
- **Push** means commit, push, and open or update the pull request. Do it only when asked.
- **Green CI.** Fix every failing check at its cause.
- **No AI attribution** in commits, pull requests, comments, tags or release notes. Use Conventional Commits.
- **Report what you saw.** Say what you ran and what you didn't. Anything unseen is "unverified".
- The `ship` skill has the full flow, from branch to release.

## Rules
| Rule | In short |
|---|---|
| [Tests first](plugins/foundation/rules/strict-tdd-no-test-bypass.md) | Failing test, then the fix. Never skip or weaken a test |
| [Client and backend boundary](plugins/foundation/rules/client-backend-boundary.md) | A client branch leaves `backend/` alone and records what it needs |
| [One design system](plugins/foundation/rules/one-design-system.md) | Reuse first, tokens only, presentational components |
| [Design taste](plugins/foundation/rules/design-taste.md) | Less text, three sizes, two weights, one accent |
| [4px spacing](plugins/foundation/rules/4px-spacing-grid.md) | Multiples of 4 on the web and in Compose |
| [Mobile-adaptive components](plugins/foundation/rules/mobile-adaptive-components.md) | Full-width actions and 44px targets in narrow containers |
| [No raw error codes](plugins/foundation/rules/no-raw-error-codes.md) | Plain cause and next step |
| [Final visual gate](plugins/foundation/rules/final-visual-gate.md) | Look at every size and theme before finishing |
| [Workers-compatible](plugins/foundation/rules/workers-compatible.md) | No runtime file reads, no unbounded waits |

Rules and skills are edited in `plugins/foundation/`. `.claude/` and `.agents/` only link to them.

## Generators are optional
Scripts that create code from a template are a shortcut, never a requirement. A feature written by hand is equally valid, and nothing may check whether a generator was used.

## Secrets
No secrets in the repo. Signing files and `.env` are ignored; add new kinds to `.gitignore` before creating them.

## Repo map
| Path | Holds | Status |
|---|---|---|
| `plugins/foundation/` | Rules and skills | Ready |
| `scripts/`, `.githooks/`, `.github/` | Branch flow, checks, CI | Ready |
| `proto/` | Protobuf messages shared by every side. See [its guide](proto/README.md) | Ready |
| `backend/` | Rust server, Postgres, Redis, live updates over MQTT. See [adding a feature](docs/adding-a-feature.md) | Ready |
| `sdk/` | Offline-first Rust client SDK and sync engine. See [how sync works](docs/how-sync-works.md) | Ready |
| `runtime/` | Local/self-hosted agent runtime crates and `nomibot-worker` | Ready |
| `desktop/` | Standalone native GPUI desktop workspace (`gpui` 0.2.2 + `gpui-component` 0.5.1) | Ready |
| `apps/` | Android & iOS apps in Compose Multiplatform (`desktopTest` for JVM tests) | Ready |
| `apps/devtools` | Debug-only inspector library. See [its guide](apps/devtools/README.md) | Ready |
| `web/` | SvelteKit website on Cloudflare Workers | Ready |
| `infra/` | Postgres, Redis, broker, storage, test mailbox and Google stand-in | Ready |

## Commands
| Command | Does |
|---|---|
| `npm test` | Tests the scripts, rules, skills and guides |
| `scripts/proto new`, `gen`, `check`, `decode` | Creates schemas and generates Rust, Kotlin and TypeScript |
| `npm run test:proto` | Tests that script |
| `docker compose -f infra/compose.yml up -d --wait --build` | Starts Postgres, Redis, broker, storage, mail and Google stand-in |
| `cd backend && cargo test --workspace` | Tests the backend |
| `cd sdk && cargo test --workspace` | Tests the SDK (add `--features devtools` for inspector tests) |
| `cd runtime && cargo test --workspace` | Tests the local agent runtime and worker |
| `cd desktop && cargo test` | Tests the native GPUI desktop app |
| `cd apps && ./gradlew desktopTest` | Tests the CMP apps and draws screens |
| `cd web && npm test && npm run check && npm run build` | Tests, type-checks and builds the web app |
| `node scripts/tokens.mjs --check` | Checks generated Compose and GPUI tokens against `tokens.css` |
| `node --experimental-transform-types scripts/smoke.mjs` | Smoke-tests the running backend |
