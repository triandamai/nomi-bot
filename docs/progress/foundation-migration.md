# Foundation Migration Checklist

In-place migration of NomiBot onto the `triandamai/app-foundation` architecture (`app-foundation@a88e8dd`) on branch `feat/migrate-to-foundation`.

## Architecture Decisions

- **Hybrid Runtime**: Foundation `backend/` manages accounts, workspaces, roles, agents, channels, threads, messages, approvals, projects, tasks, deliverables, scout, plugins, and worker coordination. Local/self-hosted CLI and API agent runtimes execute via `runtime/crates/nomibot-worker` (`WorkerRunner` + headless binary) and `FoundationBridge` embedded in `desktop/`.
- **Desktop**: Kept native **GPUI** (`gpui` 0.2.2 + `gpui-component` 0.5.1 + vendored `xattr`) as its own Cargo workspace (`desktop/`). Dropped Compose `:desktopApp` from `apps/`.
- **Mobile (`apps/`)**: Foundation Compose Multiplatform (Android & iOS, custom `Ui*` design system synced from `web/src/lib/ui/tokens.css`, MVVM + Koin + Nav3 + debug-only `apps/devtools`).
- **Web (`web/`)**: SvelteKit on Cloudflare Workers (`Home`, `Projects`, `Crew`, `Settings`, `Admin`, `/ds`).
- **Identity**: Renamed via `node scripts/rename.mjs "NomiBot" ai.nomibot.app`. Internal `foundation_*` / `app.foundation.*` package names kept as Foundation prescribes.

## Phase 1 — Bootstrap Foundation Layout

- [x] Sync `main` to `origin/main` (`93e431f`) and cut `feat/migrate-to-foundation`
- [x] Preserve `LICENSE`, `.github/CODEOWNERS`, and `docs/{architecture,decisions,progress,providers,roadmap,superpowers}/`
- [x] Move reusable runtime crates into `runtime/crates/` with `runtime/Cargo.toml`
- [x] Move native GPUI desktop into standalone `desktop/` workspace (with vendored `xattr`)
- [x] Extract Foundation baseline (`a88e8dd`): `proto/`, `backend/`, `sdk/`, `apps/`, `web/`, `infra/`, `scripts/`, `plugins/`, `.githooks/`, `.claude/`, `.claude-plugin/`, `tests/`, `DESIGN.md`, `AGENTS.md`, `CLAUDE.md`
- [x] Archive Foundation specs under `docs/foundation-specs/`
- [x] Run `node scripts/rename.mjs "NomiBot" ai.nomibot.app`
- [x] Remove `:desktopApp` from `apps/settings.gradle.kts` (keep JVM `desktopTest`)

## Phase 2 — Protobuf Schemas & Codegen (`proto/`)

- [x] Retire `proto/notes.proto` and `proto/note_drafts.proto` (and old generated outputs)
- [x] Author 12 NomiBot schemas: `agents.proto`, `approvals.proto`, `channels.proto`, `chat_drafts.proto` (Kotlin local-only), `deliverables.proto`, `messages.proto`, `plugins.proto`, `projects.proto`, `runtimes.proto`, `scout.proto`, `tasks.proto`, `threads.proto`
- [x] Resolve request/method name collisions and restore `proto/gen/rust/Cargo.toml`
- [x] Generate Rust, Kotlin, and TypeScript via `./scripts/proto gen`
- [x] Verify `./scripts/proto check` and update `proto/tests/proto.test.mjs` to use `projects.proto` (including wire byte parity check)

## Phase 3 — Backend Features & Migrations (`backend/`)

- [x] Remove `notes` migration and `backend/features/notes`
- [x] Add 6 Postgres migrations (`20270101090000_agents.sql` through `20270101140000_runtimes.sql`)
- [x] Implement 11 feature crates: `agents`, `approvals`, `channels`, `deliverables`, `messages`, `plugins`, `projects`, `runtimes`, `scout`, `tasks`, `threads`
- [x] Register all 11 features and `WITH_FILES = &["messages", "projects", "deliverables"]` in `backend/crates/server/src/lib.rs`
- [x] Fix `runtimes/ClaimJob` ambiguous CTE column `id` and interval cast in `backend/features/runtimes/src/repo.rs`
- [x] Update existing backend tests and add integration tests for `agents`, `messages` (dispatch → claim → lease → progress/approval → complete), and `projects` (`AssignWork`)

## Phase 4 — Offline-First Client SDK (`sdk/`)

- [x] Remove `sdk/features/notes`
- [x] Implement 10 synced SDK feature crates: `agents`, `approvals`, `channels`, `deliverables`, `messages`, `plugins`, `projects`, `scout`, `tasks`, `threads`
- [x] Implement local-only `ChatDrafts` service in `sdk/features/messages/src/drafts.rs`
- [x] Register all features and `start_rust_engine(...)` in `sdk/crates/sdk/src/lib.rs` (keeping `devtools` strictly off by default)
- [x] Update SDK integration tests (`common/mod.rs`, `session.rs`, `devtools.rs`, `sync.rs`, `drafts.rs`, `offline.rs`, `files.rs`)
- [x] Update `sdk/crates/engine/src/devtools/tests.rs` (`CreateNote` → `CreateAgent`)

## Phase 5 — Hybrid Worker & GPUI Desktop (`scripts/tokens.mjs`, `runtime/`, `desktop/`)

- [x] Extend `scripts/tokens.mjs` to generate `desktop/src/ds/generated_tokens.rs` alongside `Tokens.kt` and update `tests/tokens.test.mjs`
- [x] Wire `NomiTokens::dark()` / `light()` to consume generated tokens
- [x] Implement `runtime/crates/nomibot-worker` (`WorkerRunner`, headless binary, tests; uses `nomibot_plugins::build_plugin_http_client(30)` and `detect_cli_subscriptions()`)
- [x] Add `desktop/src/foundation_bridge.rs` (`start_rust_engine`, `KeyringBridgeSecrets`, `BridgeListener`, `WorkerRunner`) and fix `clippy::clone_on_copy`
- [x] Replace legacy host-gateway spawn in `desktop/src/state.rs` with `FoundationBridge::start(...)` and update `desktop/src/views/host.rs`

## Phase 6 — Compose Multiplatform Mobile (`apps/`)

- [x] Remove `apps/shared/feature/notes` and `apps/shared/testing/.../FakeDrafts.kt`
- [x] Update `Driver.kt` with all 12 NomiBot clients
- [x] Create 5 CMP feature modules: `home`, `projects`, `crew`, `scout`, `plugins` (with EN/ID strings, `:shared:files` on `projects` and `crew`)
- [x] Wire `Modules.kt`, `Places.kt`, `App.kt` (5 tabs: Home, Projects, Crew, Scout, Settings; Plugins opened from Settings via optional `onPlugins`)
- [x] Fix `CurrentWorkspace.current`, camelCase Wire client params, `UiEmpty`, and `UiIconButton` across feature ViewModels and screens
- [x] Update `AppTest.kt`, `DesktopDriverTest.kt`, `SdkTest.kt`, `FilesTest.kt`, and `settings` EN/ID copy

## Phase 7 — SvelteKit Web (`web/`)

- [x] Remove `web/src/lib/features/notes` and `web/src/routes/(app)/notes`
- [x] Update `web/src/lib/api/services.ts` and `client.test.ts`
- [x] Update EN/ID i18n (`dashboard`, `projects`, `crew`, `files.undo`, landing/settings copy)
- [x] Update `(app)/+layout.svelte` navigation and `/notes` → `/home` redirects (`+page.svelte`, `sign-in`, `admin`, `robots.txt`, `ds/+page.svelte`, `FileList.svelte`)
- [x] Build `/home`, `/projects`, `/projects/[id]`, `/crew`, and `/crew/[id]` using Foundation UI components and `Task<...>`
- [x] Update `web/e2e/` (`account.spec.ts`, `files.spec.ts`, `google.spec.ts`, `look.spec.ts`, `people.ts`, replace `notes.spec.ts` with `projects.spec.ts`)

## Phase 8 — Cleanup, Docs, CI & Template Tests

- [x] Remove legacy `rust/` and `mobile/` directories
- [x] Untrack stale `.claude/rules` and `.claude/skills` git index symlinks
- [x] Update `AGENTS.md`, `README.md`, `scripts/smoke.mjs`, and `.github/workflows/{apps,apps-release,desktop}.yml`
- [x] Update stale `notes`/`desktopApp` path quotes in `plugins/foundation/skills/{client-sdk,compose-ui,realtime,svelte-ui}/SKILL.md`
- [x] Update `tests/plugin.test.mjs`, `tests/rename.test.mjs`, and `tests/feature.test.mjs` for NomiBot's domain and native workspaces
- [x] Free ~39 GB of finished Rust `target/` caches after hitting disk limits during compilation

## Verification Matrix

| Check | Result |
| --- | --- |
| `cd backend && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check` | Passed (no backend edits since) |
| `cd sdk && cargo test --workspace --features devtools && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check` | Passed |
| `cd runtime && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings` | Passed |
| `cd desktop && cargo test && cargo clippy --all-targets -- -D warnings` | Passed (85/85 tests) |
| `cd apps && ./gradlew desktopTest` | Passed (`BUILD SUCCESSFUL`) |
| `cd web && npm test && npm run check && npm run build` | Passed (18/18 files, 70/70 tests, 0 errors, 0 warnings) |
| `npm test` | Passed (75/76 on full run, then `tests/plugin.test.mjs` 8/8 after fixing `compose-ui/SKILL.md:8`) |
| `npm run test:proto` | Passed (22/22 tests) |
| `./scripts/proto check` | Passed |
| `node scripts/tokens.mjs --check` | Passed |

## Remaining Manual / Live Verification

- [ ] Interactive visual test of native **GPUI desktop app** (`cd desktop && cargo run`) in Light and Dark themes
- [ ] Verify desktop-to-backend sync & local `WorkerRunner` execution against running `backend/` (`http://127.0.0.1:8090`)
- [ ] Interactive test of **CMP mobile apps** on Android/iOS emulators
- [ ] Visual browser review of **SvelteKit web app** (`cd web && npm run dev`) at narrow/wide viewports in Light and Dark themes
- [ ] Run `node --experimental-transform-types scripts/smoke.mjs` against a freshly started `backend/` + `infra/compose.yml`
- [ ] Run `cd web && npm run test:e2e` against the running stack
- [ ] Review `git status` / diff, commit changes on `feat/migrate-to-foundation`, and open PR when ready
