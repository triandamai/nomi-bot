# Nomi organization platform implementation log

## Phase 0 — Initial audit

- **Status:** In progress; no product code changed.
- **NomiBot baseline:** `501bbb749eb3583e174d5f8e49c8cf2a4f63bb3d` (`origin/main` at start; fetched and confirmed before audit).
- **Nomi v2 baseline:** `bccc8655267f1bff42ca462db1a8c79e530cefc1` (`main` SHA read from GitHub API; source inspected read-only because it is not an attached Delta worktree).
- **Repository state:** NomiBot began clean on `main`; audit docs are being prepared on `docs/phase-0-nomi-org-platform-audit`.
- **Current findings:** substantial reusable foundation exists in both repositories. The open problem is integration and canonical ownership, not replacing either product. See `docs/architecture/current-state.md` and `docs/architecture/target-architecture.md`.
- **Proposed boundary:** one NomiBot Rust execution authority; Nomi v2 contributes versioned intelligence and selected product UX/data, not a second orchestrator. See ADR 0001.
- **Owner direction received:** target the combined Nomi product/new Rust backend at MIT; use a Postgres-backed Rust service for shared organization/project state; build the small backend later. Keep NomiBot's existing SQLite mode for standalone/local use. The MIT target does not itself relicense upstream source; contributor and copyright provenance remains a Phase 0 gate.

### Baseline commands and outcomes

| Command | Outcome |
| --- | --- |
| `cd mobile/rust && cargo test --workspace` | **Passed.** Remote Rust client: 8 integration tests; FFI: 4 tests; doc/unit targets completed. |
| `cd mobile && ./gradlew :shared:sdk:testAndroidHostTest :shared:app:testAndroidHostTest :koverXmlReport :koverLog` | **Blocked before tests.** Gradle failed resolving the task graph because Android SDK location is missing (`ANDROID_HOME` or `mobile/local.properties`). Re-run after SDK configuration. |
| `cd rust && cargo test --workspace` | **Passed.** Full Rust workspace built and all reported unit/integration/doc-test targets completed with zero failures (90 tests). Existing warnings: deprecated `libc::uint32_t` aliases in vendored `xattr`; Cargo reports `block` and `proc-macro-error2` as future-incompatible. |
| Nomi v2 suites | **No baseline result.** GitHub Actions for the pinned Nomi v2 commit showed Backend, Desk, Frontend, Native and Relay workflows cancelled; the Backend run's four test jobs had no steps. This is not a test pass or failure. Nomi v2 is not attached as a Delta worktree, so a local suite run still requires an attached checkout and its documented services. |
| `cd rust && cargo metadata --format-version 1 --filter-platform "$(rustc -vV | sed -n 's/^host: //p')" --offline` plus summary | **Partial inventory only.** 588 registry packages resolved for the current host/default workspace features; all have license metadata. This does not validate license compatibility or cover all platforms, optional features, mobile/Kotlin, or Nomi v2. |
| `cargo deny --version`; `cargo about --version` | **Unavailable.** Neither tool is installed; no exhaustive SBOM/policy report has been generated. |

No code tests were changed, skipped, or weakened. No baseline failure is being described as an implementation regression.

## Phase 1 — Local organization/project vertical slice

- **Status:** Local domain/persistence tasks P1.3–P1.8 implemented. Phase 1 remains open until Phase 2 can demonstrate project-scoped task/execution isolation; hosted multi-user authorization and the Postgres service await the owner-provided backend.
- **Design:** ADR 0003 records local SQLite-first implementation, the single local owner identity, the future Postgres service boundary, and the explicit non-goals.
- **Domain reuse:** Existing `AgentTemplate` remains the portable agent configuration; persisted `AgentProfile` IDs are local runtime participants. The slice does not duplicate or migrate either abstraction.
- **Schema/API:** SQLite schema v2 adds local organizations/memberships, departments, projects, project context revisions, and participant relations. New organization/project commands and resulting events use schema v2; legacy envelopes and migrated event rows remain v1. Rust snapshots expose the resulting state.
- **Safety properties:** Entity writes and corresponding events commit in one transaction; project context updates use optimistic revision checks; projects are scoped by organization and context is keyed by project; human project/department membership is checked against organization membership.
- **Demonstration:** Engine integration test creates an organization, department, and project through commands, adds an agent, and reads participants/context through snapshots. Storage tests cover two-project isolation, stale context conflict, local owner stability, membership checks, migration from schema v1, event version compatibility, and persistence across reopen.
- **Verification:** Focused Rust domain tests passed (27 tests across core, storage, and engine). The full Rust workspace passed (99 tests), the mobile Rust SDK/FFI workspace passed (12 tests), and clippy with `-D warnings` passed for both workspaces. `cargo fmt --all --check` reports extensive formatting differences across the existing workspace, including files touched by this slice; no broad reformat was applied.
- **Scope limits:** No desktop/mobile org UI, Postgres adapter/service, hosted multi-user authorization, durable execution attempts, or artifact domain is claimed complete. Task and dependency state is tracked separately under Phase 2.

## Phase 2 — Project task lifecycle

- **Status:** Implemented locally through P2.4. Project task state, durable execution attempts, client-safe snapshots, runtime dispatch, retry/backoff, handoff, approval, cancellation, and recovery are in place. Hosts own the long-running worker loop.
- **Design:** ADR 0004 chooses a separate project-scoped `Task` domain rather than overloading runtime `delegations` or workflow-run records.
- **P2.1 task slice:** Schema v3 stores task lifecycle/dependencies, participant-based assignment, idempotent task-command receipts, and event/correlation/causation metadata. Commands and task list/detail snapshots run through the Rust engine.
- **P2.1 verification:** Core 14 tests, storage 13 tests, and engine task tests 2 tests passed. Coverage includes schema-v1/v2 migrations, task durability across reopen, idempotent replay/conflict, assignment and dependency scope, cycle rejection, status gating, and event metadata.
- **P2.1 workspace checks:** `cd rust && cargo test --workspace` passed (104 tests); `cd mobile/rust && cargo test --workspace` passed (12 tests). Clippy with `-D warnings` passed in both Rust workspaces. The targeted `rustfmt --check` for the task storage module and task integration tests passed. `cargo fmt --all --check` still reports extensive workspace formatting diffs; no broad reformat was applied. `git diff --check` passed.
- **Tracking:** P2.1a–P2.1d, P2.2a–P2.2c, P2.3, P2.4, P2.5a–P2.5b, P2.6a, and P2.6b are implemented locally. A background worker loop and configurable retry policy are follow-ups.

### P2.2 — Durable execution attempts

- **Status:** Implemented locally; delegation/runtime execution is not connected.
- **Design:** ADR 0005 defines attempt identity, lease fencing, checkpoint storage, operation idempotency, event boundaries, and non-goals.
- **Implementation:** SQLite schema v4 stores queued/running/succeeded/failed attempts, one active attempt per task, expiring worker leases with monotonically increasing fencing generations, bounded revisioned checkpoints, and operation receipts. `NomiBotEngine` exposes Rust methods that publish committed attempt events to subscribers. Checkpoint contents stay outside the event log; writes reject strings matched by the existing probable-secret heuristic, which is defense in depth rather than encryption or a complete detector.
- **Verification:** Focused core tests passed (14), storage tests passed (15), and engine task tests passed (3). Full `cd rust && cargo test --workspace` passed (107 tests); full `cd mobile/rust && cargo test --workspace` passed (12 tests). Clippy with `-D warnings` passed in both Rust workspaces. Coverage includes v3→v4 migration, reopen/reclaim recovery, checkpoint persistence, lease renewal, stale worker/revision rejection, idempotent operation replay, and engine event publication.
- **Formatting:** `cd rust && cargo fmt --all --check` remains failing on extensive workspace formatting differences. `git diff --check` passed; no workspace-wide formatting pass was applied.
- **Scope limits:** No runtime adapter executes work from these attempts; completion does not finalize task status. Retries, task cancellation, approvals, and runtime handoff remain later Phase 2 work.
- **P2.6b snapshots:** Rust snapshot queries expose ordered task attempt history and individual attempt details with matching execution events. Client views contain status, lease generation, timestamps, and checkpoint revision, but not checkpoint JSON. Event retrieval is scoped by task correlation and filtered by attempt ID, with a bounded event limit.
- **P2.6b verification:** `engine_execution_operations_publish_persisted_attempt_events` verifies multiple attempts remain isolated in their detail event projections, zero-limit requests stay bounded, and checkpoint contents are not serialized.
- **Tracking:** P2.2a–P2.2c, P2.3, P2.4, P2.5a–P2.5b, P2.6a, and P2.6b are implemented locally. Schema v6 extends the earlier v4 attempt model; see the P2.4 section below.

### P2.3 — Durable delegation scheduling

- **Status:** Implemented for the task-queue orchestration boundary. Runtime invocation and handoff remain tracked under P2.4.
- **Design:** ADR 0006 uses task prerequisites for sequential ordering, independent eligible tasks for parallel work, parent/child links for supervisor fan-out/fan-in, and a versioned Rust command to dispatch ready children without moving orchestration into clients.
- **Implementation:** SQLite schema v5 adds nullable task parent links. `CreateSubtask` creates an idempotent child only from an in-progress same-project parent; assignment validates project membership. `DispatchReadySubtasks` atomically transitions eligible agent-assigned children to in-progress and creates their execution attempts. The transaction includes task status events, attempt events, and the command receipt, so replay does not enqueue duplicate attempts. Independent children enter the queue together; when a prerequisite child succeeds, the same transaction dispatches newly-ready siblings. Human-assigned and unassigned children remain pending. Parent success remains gated on all direct children succeeding.
- **Verification:** `supervisor_dispatch_queues_ready_subtasks_and_respects_dependency_order` checks parallel claims, sequential prerequisite gating, event counts, replay idempotency, and supervisor completion. Existing hierarchy tests cover subtask replay, pending-parent rejection, parent/child snapshots, and fan-in gating. Core tests require schema v4 for the new command; storage migration tests cover schema-v3 to v5.
- **Scope boundary:** This slice created durable worker queue entries. P2.4 subsequently connected those entries to `AgentRuntime`, including durable handoff, retry, approval, cancellation, and recovery.

### P2.5b — Fake-runtime execution races

- **Status:** Implemented for lease reclaim and runtime cancellation/finish ordering.
- **Verification:** `fake_runtime_reclaim_fences_the_crashed_workers_completion` runs a fake runtime, reopens the file-backed engine after the first worker crashes before the finish write, reclaims the same attempt with a newer fencing generation, and rejects the old worker's late completion. `fake_runtime_cancellation_wins_over_a_late_success_completion` gates a fake runtime, sets its cancellation flag while it is running, persists the failed/cancelled attempt result, and rejects a subsequent success from that lease.
- **Scope boundary:** These tests established attempt fencing and fake-runtime race coverage. P2.4 subsequently added task-level cancellation propagation and runtime handoff.

### P2.4 — Runtime task orchestration

- **Status:** Implemented locally; Phase 2 exit criteria are met for a host-driven worker.
- **Design:** ADR 0008 keeps claiming, outcome mapping, retries, child scheduling, approvals, and cancellation in Rust. `run_next_execution` is the one-at-a-time worker entry point; a host owns its loop and shutdown policy.
- **Implementation:** SQLite schema v6 migrates existing attempts while preserving lease generations and checkpoints, and adds due times plus awaiting-approval/awaiting-children states. The engine now selects the assigned native or ACP runtime, passes task/attempt context to NativeEngineRuntime, persists assistant replies, and transitions successful tasks. Runtime handoffs create idempotent child tasks, dispatch eligible children, pause supervisors without a lease, and requeue the parent after all children succeed. Retryable provider/runtime failures create bounded exponential-backoff attempts; non-retryable and exhausted failures are terminal. Cancellation sets the runtime flag, cancels active attempts and unfinished descendants, and prevents stale completion from winning. Approval decisions are tied to task/attempt identity, recover on startup if accepted or declined before a crash, and resume accepted native tool execution with a one-time grant matched to tool arguments.
- **Verification coverage:** Fake-runtime integration tests exercise reply completion, automatic runtime selection, retry scheduling, handoff/fan-in, child failure propagation, approval accept/decline and restart recovery, task cancellation during a running turn, descendant cancellation, crash reclaim, and stale completion fencing. A NativeEngineRuntime test verifies the task approval grant is argument-scoped and consumed once. A schema-v5 migration test verifies running leases/checkpoints survive schema-v6 migration and reclaim.
- **Checks:** `cd rust && cargo test --workspace` passed (126 tests); `cd rust && cargo clippy --workspace --all-targets -- -D warnings` passed. `cd mobile/rust && cargo test --workspace` passed (12 tests) and mobile Clippy passed. Targeted `rustfmt --check` across changed Rust files and `git diff --check` passed. `cargo fmt --all --check` still reports pre-existing formatting differences in unrelated Scout/plugin files; no wider workspace formatting was applied. Kotlin tests were not run because no Kotlin sources changed.
- **Scope limits:** `run_next_execution` claims one item; the daemon/desktop does not yet own a continuously running worker loop or configurable concurrency/retry policy. ACP-specific permission approval behavior remains adapter-specific. External side effects remain at-least-once, not exactly-once.
- **Schema renumbering:** When this work was integrated after the provider and artifact slices, its hierarchy and orchestration migrations became schema v8 and v9. References to v5/v6 in the Phase 2 sections above describe the original branch numbering.

## Phase 3 — Provider ecosystem

- **Status:** Phase 3 complete locally; live-provider verification remains. P3.2 adds provider accounts/models with compatibility projection and OS-keyring persistence. P3.5 adds endpoint model catalogs, health/error presentation, model selection, and retry handling. Multi-account management UI remains in Phase 7.
- **P3.1 inventory:** ADR 0007 records current provider adapters, provider/runtime configuration boundaries, existing credential flow, and that subscription CLI authentication is distinct from API access.
- **Credential boundary:** `ProviderConfig.api_key_inline` remains accepted as a compatibility input but is no longer persisted by new writes or returned by `Storage::list_providers`. `UpsertProvider` writes it to the injected `SecretStore` using the supplied reference or `provider:<id>` and requires successful readback before reporting success. Engine startup clears legacy SQLite copies only when the host store explicitly reports secure persistence and can read back every migrated value. Desktop and daemon now inject the OS-keyring adapter; tests continue to use in-memory or fake stores.
- **Verification:** Storage tests prove new inline input is neither persisted nor returned and legacy values can be cleared after secure migration. Engine tests verify provider command redaction and startup loading of legacy values without falsely claiming durable migration.
- **P3.3 provider paths:** Existing HTTP-mock tests cover Anthropic, Gemini, and OpenAI-compatible streaming; the provider factory now also exercises configured local Ollama and LM Studio-compatible endpoints without API keys. These are protocol tests, not live-account or provider-terms validation.
- **P3.2 provider-account slice:** ADR 0009 keeps `ProviderKind` as the provider-family identity, adds persisted `ProviderAccount` records, and treats existing `ProviderConfig` commands/snapshots as a compatibility projection. Schema v5 migrates existing connection rows without losing endpoint/default-model/account state. Legacy inline values are kept only in a migration-only database column until a secure `SecretStore` readback succeeds. Provider-scoped `Model` descriptors are introduced; runtime remains modeled by the existing `AgentRuntimeKind`, `AcpFlavor`, and adapter trait rather than a duplicate table.
- **P3.2 verification:** Tests cover multiple accounts for one provider kind, legacy DTO compatibility, schema-v4-to-v5 migration, legacy credential retention/redaction, and secret-store-before-environment credential resolution.
- **Checks:** `cd rust && cargo test --workspace` passed (118 tests); Rust Clippy with `-D warnings` passed. `cd mobile/rust && cargo test --workspace` passed (12 tests) and mobile Clippy passed. Targeted `rustfmt --check` for changed Rust files and `git diff --check` passed. Kotlin tests were not run because no Kotlin sources changed.
- **Scope limits:** The existing desktop provider selection remains provider-family oriented even though storage and command IDs can address multiple accounts. Real keychain behavior, live provider/runtime sign-in, account entitlements, quota, and terms have not been verified in this environment; the user plans to perform that real-world verification.

### P3 implementation follow-up — OS keyring and CLI auth checks

- **Design:** ADR 0010 chooses platform credential managers rather than an encrypted application file with a separate root-key problem. ADR 0011 changes Phase 6 from an internal-only Nomi organization to an optional community reference organization and records the unresolved license constraint.
- **Credential storage:** Added `KeyringSecretStore` backed by Apple Keychain, Windows Credential Manager, and Linux Secret Service. Credential service/account metadata is namespaced and hashed; if the OS store is unavailable, the adapter reports no secure persistence and provides no plaintext fallback. Desktop and daemon now use this adapter; test boot paths remain in-memory.
- **TDD coverage:** Fake-backend tests cover keyring namespacing, secret read/write/delete, unavailable-backend behavior, and secure migration readback before clearing legacy SQLite data.
- **CLI compatibility:** Claude Code and Codex auth-material checks are unit tested using isolated home directories without requiring API keys. Antigravity invocation now follows the official CLI headless `-p <prompt>` argument form and uses the official download page. These are mocked/documentation checks, not live sign-in tests.
- **Antigravity boundary:** Removed the unsupported manual auth-code entry path, which stored a code in SQLite metadata and injected it into child-process environments. Startup deletes legacy metadata and removes the old environment variable; sign-in now belongs exclusively to the official CLI. A separate auth status represents Antigravity as CLI-managed rather than falsely reporting a local file-based login check.
- **Model discovery hardening:** Gemini model discovery now uses the configured base URL and `x-goog-api-key` header instead of putting a credential in the query string. Mocked tests verify connected-account auth and that a 401 response does not echo the credential.
- **Checks passed:** Rust workspace tests (128), Rust Clippy with `-D warnings`, mobile Rust workspace tests (12), mobile Rust Clippy, focused API/keyring/auth/retry/capability tests, and `git diff --check`. `cargo fmt --all --check` and changed-file rustfmt checks remain red on pre-existing formatting drift in plugin, Scout, and desktop view files; no mass-format was applied. Kotlin tests and real provider/keychain sign-in were not run.

## Phase 4 — Capability and artifact system

- **Design:** ADR 0013 reuses `ToolRegistry` as the source of truth for capability availability. Capability declarations are explicit adapter bindings, not inferred from plugin names, model IDs, remote MCP descriptions, or skill text. Capability metadata does not authorize execution.
- **Implementation:** Added the ten initial core-owned typed IDs and a deterministic `ToolRegistry` availability query. Built-in `run_command` is bound to `code.execute`; file read/list/write/edit tools are bound to `code.repository`. Other IDs are visible but unavailable until verified adapters register.
- **TDD:** Added an integration test for available/unavailable IDs, stable serialized IDs, and removal after tool unregister. The test was run red first (missing registry/type), then passed after implementation.
- **Artifact slice:** Schema v6 and core types persist project-scoped artifact ownership, kinds, immutable versions, provenance, input-version lineage, media type, content hash, and size. Bytes live at content-addressed paths under the data directory; SHA-256 is checked on read. `ArtifactCreated` and `ArtifactVersionCreated` events carry metadata only, never binary data. Creation, revision, listing, metadata reads, and content reads require project participation. Design is in ADR 0014.
- **TDD:** Artifact tests were run red before implementation (missing artifact API/types, event variants, actor arguments, and read gates); green tests cover v5-to-v6 migration, persistence across reopen, two versions and input lineage, metadata-only events, project-participant membership checks for writes and reads, failed-lineage rollback, path validation, and blob tamper detection.
- **Engine/client slice:** Added command schema v4 for artifact create/revision/download and review request/resolution. Artifact metadata/list/detail/version/review snapshots check membership; binary create/revision/download commands are capped at 4 MiB. Engine publishes the exact event envelopes returned by the storage transaction (avoids querying the event log after commit). Added an end-to-end engine integration test for create/download/denial/review flow.
- **Security boundary:** Participant IDs are fields in the command/query, not authenticated principals. Existing local command transport has no organization-member session binding; these endpoints are not safe to expose to remote clients until that identity boundary is implemented. Agent IDs and member IDs are validated for project participation by storage, with human-only review resolution and no self-approval.
- **Remaining Phase 4:** role-specific policy, deletion/garbage collection, richer streaming, preview/export metadata, crash recovery and creative adapters/workflows remain open. Phase 5 stays unstarted until P4 exit criteria are met.
- **Checks:** Latest Rust workspace run passed (136 tests) and Rust Clippy passed with `-D warnings`; `git diff --check` passed. Mobile Rust (12 tests) and Clippy passed earlier during Phase 3 but were not rerun after the latest Phase 4 changes. Full Rust format check still has previously observed repository drift; focused formatting is checked for files changed in this slice. Kotlin tests, live provider/keyring flows, authenticated remote identity binding, and UI preview/export flows were not exercised.

### P4 completion — delivery, roles, and recovery

- **Design:** ADR 0016. Bounded masked previews, recorded exports, project roles, blob recovery, and paired devices that can act only as the local owner.
- **TDD:** `artifact_delivery_tests.rs` (7 tests), including lineage from a project the author has not joined.

## Phase 5 — Creative Studio

- **Design:** ADR 0017. Task plans with deliverables, production adapters, the Studio crew, and revisions. Schema v11.
- **TDD:** `studio_tests.rs` and `production_tests.rs` cover every deliverable category with fake media, restart after saving, lease renewal, and a missing media account.
- **Demonstrated:** local ffmpeg assembled a 6-second 1280×720 MP4 with sound from generated test images and audio.
- **Not verified:** real image or narration accounts.

## Phase 6 — Reference organization

- **Design:** ADR 0018. `reference_organization_tests.rs` (5 tests) covers installation, the build demo across a restart with a scripted model, missing accounts, and removal.
- **Not verified:** the demo with real accounts.

## Phase 8 — Automation

- **Design:** ADR 0019. Schema v12. `automation_tests.rs` (13 tests) covers catch-up after a restart, duplicate triggers, limits, approval across a restart, cancellation, exhausted retries, loops, routines, and workflow approval.
- **Notifications:** the desktop app says on any page when a run waits for approval or could not finish.

## Phase 9 — Ecosystem

- **Design:** ADR 0020. Schema v13. `crew_package_tests.rs` (7 tests) covers private data, forged and hostile packages, version order, remix credit, updates, and packaged plans.

## Phase 7 — Unified interface

- **Design:** ADR 0021. The engine gained an organization overview, plan inspection, and plain-language assignment (`overview_tests.rs`, 5 tests). The desktop app gained the Organization page (16 state tests).
- **Bugs found on the way:** the desktop sent every command as schema version 1, so all newer commands were refused; it now sends the current version. Plan steps were listed in random order; they now follow the plan. The schema-v1 migration test did not remove the newest tables before migrating; it now does and also checks that they are recreated.
- **Isolation (P1.9):** a new test runs the same agent in two projects and checks that the second model request contains nothing from the first.
- **Rendering check:** a temporary build with throwaway data opened thirteen views, one of them in light mode, without a crash. Screenshots were not possible because the terminal has no Screen Recording permission, so the look of the page is unverified.

### Checks after the final edit

- `cd rust && cargo test --workspace`: 225 passed, 0 failed, 0 ignored. Clippy with `-D warnings`: passed.
- `cd mobile/rust && cargo test --workspace`: 12 passed. Clippy with `-D warnings`: passed.
- Kotlin tests were not run: no Android SDK here, and no Kotlin file changed.

## Trust and basics

- **Design:** ADR 0022. The simulated email and Google sign-in, the demo start page, sample Studio projects, and made-up console lines are gone. The tests that protected them changed because the maintainer asked for this.
- **Added:** a local name, a start page with real work, shortcuts (search, settings, four pages, Escape), notices that clear themselves, and readable text colors.
- **TDD:** `profile_tests.rs`, `home_tests.rs`, `navigation_tests.rs`, the contrast test, and `window_tests.rs`, which types and presses shortcuts in a test window and draws every page in both themes.
- **Not verified:** how the pages look, tab order, and screen readers.
- **Checks after the final edit:** `rust/`: 239 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## Crew members from a description

- **Design:** ADR 0023. Scout picks the specialist a new crew member is built on, unless the person chooses General. The full "New crew member" page replaces the dialog.
- **Tests:** `crew_purpose_tests.rs` (8 tests) covers Scout's choice, unclear and late answers, General, and permissions. `new_crew_tests.rs` (5 tests) and one window test cover the page.
- **Changed test:** `create_crew_member_creates_native_and_acp_agents_and_selects_them` protected the removed dialog. Its checks on selection, look, runtime, and notice moved to `new_crew_tests.rs`. Two behaviors are gone: a name filled in for an empty field, and the "Custom Specialist" title.
- **Not verified:** how the page looks, and Scout's choices with a real provider.
- **Checks after the final edit:** `rust/`: 252 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## Five places and one Studio

- **Design:** ADR 0024. The side bar has labeled Home, Projects, Crew, Discover, and Settings. The Studio list beside the crew is gone, and its lost chats are listed again.
- **Tests:** six new tests in `navigation_tests.rs`, including a restart with an old Studio chat, and one in `storage_tests.rs`. The window test draws every page, including Discover and a crew member with several chats.
- **Changed tests:** `studio_projects_filter_create_and_open_session` protected the removed Studio list; its Settings checks stay as `settings_open_on_the_tab_that_was_asked_for`. The shortcut test follows the new order. One check in `home_tests.rs` read the removed list.
- **Not verified:** how the side bar and pages look.
- **Checks after the final edit:** `rust/`: 259 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## Project type and shared folder

- **Design:** ADR 0025. Schema v14. Tasks P10.1 to P10.5; P10.6 to P10.14 are not started.
- **Tests:** `project_folder_tests.rs` (7 tests) covers new and chosen folders, a restart, two agents sharing files, a missing folder, unsafe and overlapping folders, removal, and paired devices. `projects.rs` (2 tests) covers folder rules and names. One storage test upgrades from schema v13, and one desktop test checks a new project's folder.
- **Bugs found on the way:** a link or `..` in a path could lead a confined agent's file tools outside its folder, and cutting long text in the middle of a non-English letter crashed the tool. Two tests in `plugins_tests.rs` failed first and now pass.
- **Not verified:** a run with a real provider account in a real project folder, and Windows paths.
- **Checks after the final edit:** `rust/`: 272 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## New project page

- **Design:** ADR 0025, task P10.6. The page asks for Code or Creative, a type, what it should be, a name, and a folder. Afterwards Work or Studio opens with the description already filled in as the first request.
- **Tests:** `new_project_tests.rs` (6 tests), one window test that types a project, and one engine test for the crew and context.
- **Changed tests:** the name-only dialog is gone, so the Escape test opens the organization dialog instead; its checks are the same. Tests that need a plain project use a helper in `organization_tests.rs`.
- **Not verified:** how the page looks, and the folder picker, which tests cannot press.

## Projects from a Git repository

- **Design:** ADR 0025, task P10.7. Copying runs in the background, so the window stays usable.
- **Tests:** accepted and refused addresses, copying a local test repository, a failed copy that leaves nothing behind, a taken name, paired devices, and the form keeping what was typed.
- **Not verified:** a copy from GitHub or another host, a private repository, and the 10-minute limit.

## Project workspace

- **Design:** ADR 0026, tasks P10.8 to P10.11, P10.13, and P10.14. P10.10b (slides and video inside the app) is not done.
- **Tests:** `plan_control_tests.rs` (5 tests), one engine test for listing and reading files, `workspace_tests.rs` (6 tests), and a window test that types a request, adds a step, and draws both tabs in both themes. The desktop tests were written together with the page, not before it.
- **Changed tests:** a new project now opens its workspace, so three tests expect that page instead of Work or Studio. The creative test keeps its checks on Studio's file type and crew.
- **Not verified:** how the page looks, dragging the bar, "Use another model" by hand, and a run with a real provider account.
- **Checks after the final edit:** `rust/`: 298 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## Running a code project

- **Design:** ADR 0027, task P10.12. P10.12b (a running website inside the Preview tab) is not done.
- **Tests:** `project_run_tests.rs` (5 tests, seen failing first) covers finding the command, links, output, stopping a program with its helper, limits, and a changed command. Three unit tests cover addresses, console text, and keys. Two desktop tests and a window test cover the page.
- **Not verified:** how the card looks, a real `npm`, Cargo, or Go project, Windows, and opening the browser.
- **Checks after the final edit:** `rust/`: 309 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## Slides and video in the preview

- **Design:** ADR 0026, task P10.10b. P10.10c (video inside the app) is not done.
- **Bug fixed:** a presentation showed its HTML source instead of its slides, in projects and in Studio.
- **Tests:** `slides_tests.rs` (3 tests) and two desktop tests, all seen failing first except the check that other pages are not slides, plus a window test.
- **Not verified:** how slides look, and opening a real video in a player.
- **Checks after the final edit:** `rust/`: 315 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## Sites and video inside the project

- **Design:** ADR 0028, tasks P10.10c and P10.12b. macOS only; other systems open the browser or player.
- **Tests:** `web_view_tests.rs` (3 tests) and three desktop tests, seen failing first, plus a window test. Test windows have no system window, so these do not open the real view.
- **Tried once by hand-written probe on macOS, not kept:** the real view loaded a page and a local server, played a video, and refused a hidden file, a file outside the folder, and another site.
- **Not verified:** how it looks in the project page, resizing the bar beside it, and the hiding under dialogs in the real app.
- **Checks after the final edit:** `rust/`: 321 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## Project page follows the design

- **Design:** ADR 0026 (update), task P10.15. P10.17 to P10.19 are not done.
- **Bug fixed:** a long request in the project chat was squeezed into a narrow strip that nobody could read. Code and console text also used an ordinary font on macOS.
- **Tests:** a window test measures the request and was seen failing first (28 by 2120 pixels). New tests cover approval and changes in the chat, typing and Enter, and resizing with the mouse and keys. Seven new state tests; five were written together with the code, not before it.
- **Looked at:** 13 states of the page in the dark and light themes, and the slides in the smallest window, photographed from the real app with sample data by a temporary harness that is not kept.
- **Not verified:** Windows and Linux, a run with a real provider account, and a site or video inside the new layout.
- **Checks after the final edit:** `rust/`: 332 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## A folder for older projects

- **Design:** ADR 0025, task P10.16.
- **Tests:** three engine tests in `project_folder_tests.rs`, seen failing first: a folder is given once, unsafe or used folders are refused and leave nothing behind, and it waits until work has stopped. A desktop test, written together with the code, gives a folder and then lists a file in it.
- **Looked at:** the Files tab of such a project in the light theme.
- **Not verified:** the system's folder window by hand.
- **Checks after the final edit:** `rust/`: 336 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## One message starts the work

- **Why:** the owner found the flow had too many clicks and approvals.
- **Design:** ADR 0029, tasks P10.20 to P10.22.
- **Tests:** eight engine tests in `begin_project_tests.rs`, plus core, command-line, state, and window tests. Most were written before the code and could not compile without it. The tests for taking turns and for changing the same file were also seen failing with that code switched off.
- **Changed tests, because the owner asked for this behavior:** a request now starts at once instead of waiting; a finished file is no longer asked about in the chat or on Home; a request without a name is enough to make a project. Plans that wait are still tested through "Change the plan".
- **Looked at:** the start page with its choices, a queue of two requests, a question about a command, and finished slides, in pictures of the real app with sample data.
- **Not verified:** a run with a real Claude Code, Codex, or Gemini account, so saving files with the new launch options is untested in practice. Windows and Linux.
- **Checks after the final edit:** `rust/`: 355 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## Home starts a project too

- **Why:** the owner asked for the start box on Home as well.
- **Design:** ADR 0029 (update), task P10.23. Home and New project draw the same box and share one form. What was typed is cleared only after the project exists.
- **Moved:** the message box for chat, its attachments, and its model choice are on the Crew page, no longer on Home.
- **Tests:** one state test and two window tests, seen failing first: typing on Home without a click makes the project and opens it, a finished project does not pull someone off another page, and the question link opens the crew's chat ready for typing.
- **Looked at:** Home when empty, with work in progress, and with the type choices open, in pictures of the real app with sample data.
- **Not verified:** a run with a real provider account. Windows and Linux.
- **Checks after the final edit:** `rust/`: 358 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## Projects page grouped by what is made

- **Design:** task P10.17, under ADR 0024 and 0029. The page is still named Projects; the design's name, Studio, belongs to the new side menu (P10.18).
- **What it shows:** each project's type, how it is going, and its folder, with the latest work first. A click anywhere on a row opens the project.
- **Fixed:** this page still asked people to approve finished files, which ADR 0029 ended. It now uses the same rule as Home. A new person is offered a first project instead of having to create an organization.
- **Tests:** three state tests and a window test, seen failing first.
- **Looked at:** the page with projects and without any, in pictures of the real app with sample data, also in the smallest window.
- **Not verified:** opening a project from this page with the keyboard. Windows and Linux.
- **Checks after the final edit:** `rust/`: 362 passed, 0 failed, 0 ignored; Clippy with `-D warnings` passed. `mobile/rust/`: 12 passed; Clippy passed. Kotlin tests were not run: no Kotlin file changed.

## Threads, and Projects becomes Studio

- **Design:** ADR 0030, task P10.18a. The owner agreed to add each place only when its page works.
- **Fixed on the way:**
  - A quick answer was shown twice: once as a message and once as words still being written.
  - Words being written for one thread could show in another thread with the same crew member.
  - Long names in Studio and Threads now end with "…" instead of being cut off.
- **Tests:** one storage test, six state tests, and a window test, seen failing first. The test that listed five places now expects six, as the owner asked.
- **Looked at:** Threads with conversations and with a new thread, and Studio, in pictures of the real app with sample data, also in the smallest window.
- **Not tested automatically:** the "…" at the end of long names. It was only checked in pictures.
- **Not verified:** a run with a real provider account. Windows and Linux.
- **Checks after the final code edit:** 370 Rust tests passed, 0 failed, 0 ignored. 12 mobile Rust tests passed. Clippy is clean in both.

## Workflows that can be written and run

- **Design:** ADR 0031, task P10.18c. The page left Settings and is now a place in the menu.
- **Correction:** the earlier plan said this page mostly had to move. It could only add a sample, so writing, running, and stopping had to be built first.
- **Fixed on the way:**
  - A step or routine that needed permission was counted as done.
  - The side menu was too narrow for the word Workflows.
- **Tests:** one storage test, two runner tests, three engine tests, ten state tests, and two window tests, seen failing first, except the window test for writing and running one, which was written together with the page. The menu test now expects seven places.
- **Looked at:** the list, a waiting run, the editor, and the empty page, in pictures of the real app with sample data in a small window.
- **Not verified:** a run with a real provider account, including Stop during a long answer. Windows and Linux.
- **Checks after the final code edit:** 388 Rust tests passed, 0 failed, 0 ignored. 12 mobile Rust tests passed. Clippy is clean in both.

## Workflows on a schedule

- **Design:** ADR 0032, tasks P10.18f and P10.18g.
- **Tests:** one core, five storage, two engine, and three state tests, seen failing first, except that a schedule that is off has no next time, which the empty code already met. The test of the background clock was written after the code and was seen failing with the clock disconnected. The window test for writing a workflow now also picks a schedule.
- **Looked at:** the list, the editor, and a waiting workflow on Home, in pictures of the real app with sample data in a small window.
- **Not verified:** a real wait until the clock reaches the time. Tests move the time instead. Windows and Linux.
- **Checks after the final code edit:** 399 Rust tests passed, 0 failed, 0 ignored. 12 mobile Rust tests passed. Clippy is clean in both.

## Library

- **Design:** task P10.18b. The Library lists everyone in the crew. Connectors (P10.18i) and choosing whom Nomi may pick (P10.18j) are left out, because nothing behind them works yet.
- **Different from the design:** it shows the instructions a crew member was given instead of "Good at" labels, because no such labels are stored.
- **Tests:** four state tests and two window tests, seen failing first. The menu test now expects eight places.
- **Looked at:** a short crew and a long one, in pictures of the real app with sample data in a small window.
- **Not verified:** a run with a real provider account. Windows and Linux.
- **Checks after the final code edit:** 405 Rust tests passed, 0 failed, 0 ignored. 12 mobile Rust tests passed. Clippy is clean in both.

## Asking one crew member in a project

- **Design:** task P10.19. The message box says who is asked: the whole crew, or one member until another choice is made. Opening a project starts with the whole crew.
- **Engine:** `AskCrewMember` makes a plan of one step. It refuses anyone who is not in the project. A name after @ in the text does not change the choice.
- **Also changed:** someone who does a whole request alone now sees the last three results of the project, so a question about them makes sense. This includes requests that name someone with @.
- **Limit:** an answer from one member is text in the chat. In a project that makes a file, such as slides, changing that file is still a message to the whole crew or "Request changes".
- **Tests:** two engine tests, one state test, and one window test, seen failing first.
- **Looked at:** the open list and a question to one member, in pictures of the real app with sample data in a small window.
- **Not verified:** a run with a real provider account. Windows and Linux.
- **Checks after the final code edit:** 409 Rust tests passed, 0 failed, 0 ignored. 12 mobile Rust tests passed. Clippy is clean in both.

## Usage

- **Design:** task P10.18d. A request is one time a crew member is put to work: a chat message, a project step, a workflow step, or Scout choosing something. It counts when the work begins, so a failed one counts too.
- **Stored:** who, what ran them, and when, in one new table (schema 16). Never what was asked or answered. Counts stay when a crew member is removed.
- **Left out of the design:** how much is left on a plan, the 80% warning, and finishing on this computer (P10.18k). Nomi does not get those limits, so it would have to make the numbers up.
- **Limits:** counting begins with this version. Pictures, audio, and video made by a tool are not counted by themselves, and neither are helpers a crew member starts.
- **Fixed on the way:** nine places did not fit in the smallest window. The menu now uses less space when the window is short.
- **Tests:** four storage tests, two engine tests, three state tests, and two window tests, seen failing first. The menu test now expects nine places.
- **Looked at:** the page with and without use, in pictures of the real app with sample data in a small window.
- **Not verified:** a run with a real provider account. Windows and Linux.
- **Checks after the final code edit:** 420 Rust tests passed, 0 failed, 0 ignored. 12 mobile Rust tests passed. Clippy is clean in both.
