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

- **Status:** In progress; project task state and durable execution-attempt persistence are implemented. Runtime orchestration remains open.
- **Design:** ADR 0004 chooses a separate project-scoped `Task` domain rather than overloading runtime `delegations` or workflow-run records.
- **P2.1 task slice:** Schema v3 stores task lifecycle/dependencies, participant-based assignment, idempotent task-command receipts, and event/correlation/causation metadata. Commands and task list/detail snapshots run through the Rust engine.
- **P2.1 verification:** Core 14 tests, storage 13 tests, and engine task tests 2 tests passed. Coverage includes schema-v1/v2 migrations, task durability across reopen, idempotent replay/conflict, assignment and dependency scope, cycle rejection, status gating, and event metadata.
- **P2.1 workspace checks:** `cd rust && cargo test --workspace` passed (104 tests); `cd mobile/rust && cargo test --workspace` passed (12 tests). Clippy with `-D warnings` passed in both Rust workspaces. The targeted `rustfmt --check` for the task storage module and task integration tests passed. `cargo fmt --all --check` still reports extensive workspace formatting diffs; no broad reformat was applied. `git diff --check` passed.
- **Tracking:** P2.1a–P2.1d, P2.2a–P2.2c, P2.5a, and P2.6a are implemented; P2.3, P2.4, P2.5b, and P2.6b remain open in `docs/roadmap/implementation-roadmap.md`.

### P2.2 — Durable execution attempts

- **Status:** Implemented locally; delegation/runtime execution is not connected.
- **Design:** ADR 0005 defines attempt identity, lease fencing, checkpoint storage, operation idempotency, event boundaries, and non-goals.
- **Implementation:** SQLite schema v4 stores queued/running/succeeded/failed attempts, one active attempt per task, expiring worker leases with monotonically increasing fencing generations, bounded revisioned checkpoints, and operation receipts. `NomiBotEngine` exposes Rust methods that publish committed attempt events to subscribers. Checkpoint contents stay outside the event log; writes reject strings matched by the existing probable-secret heuristic, which is defense in depth rather than encryption or a complete detector.
- **Verification:** Focused core tests passed (14), storage tests passed (15), and engine task tests passed (3). Full `cd rust && cargo test --workspace` passed (107 tests); full `cd mobile/rust && cargo test --workspace` passed (12 tests). Clippy with `-D warnings` passed in both Rust workspaces. Coverage includes v3→v4 migration, reopen/reclaim recovery, checkpoint persistence, lease renewal, stale worker/revision rejection, idempotent operation replay, and engine event publication.
- **Formatting:** `cd rust && cargo fmt --all --check` remains failing on extensive workspace formatting differences. `git diff --check` passed; no workspace-wide formatting pass was applied.
- **Scope limits:** No runtime adapter executes work from these attempts; completion does not finalize task status; retries, cancellation, approvals, delegation, and client execution snapshots remain later Phase 2 work.
- **Tracking:** P2.2a–P2.2c are implemented. P2.3, P2.4, P2.5b, and P2.6b remain open in `docs/roadmap/implementation-roadmap.md`.
