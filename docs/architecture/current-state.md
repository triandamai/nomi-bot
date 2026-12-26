# Nomi ecosystem: current state

Audit baseline: `nomi-bot` at `501bbb749eb3583e174d5f8e49c8cf2a4f63bb3d` and `nomi-v2` at `bccc8655267f1bff42ca462db1a8c79e530cefc1`, both default branches as inspected for Phase 0. This is a repository-level audit, not a line-by-line security or dependency-license certification.

## Executive summary

The ecosystem already has substantial foundations for an AI workforce. NomiBot is a deterministic Rust execution substrate with persistent local state, multiple runtimes, tools, providers, approvals, memory, workflows, and desktop/mobile clients. Nomi v2 is a separate Rust-backed product with organization and project concepts, richer agent/crew intelligence, a broad user experience, creative production flows, and evaluation infrastructure.

The main gap is not a lack of agent features. It is the absence of a shared domain and execution contract across two independently implemented systems. The projects currently have different persistence models, event protocols, agent abstractions, deployment assumptions, and licenses. The recommended path is to preserve and compose the foundation—not port either application wholesale.

## Phase 1 local-mode update

The first Rust vertical slice persists organizations, local owner membership, departments, projects, per-project context revisions, and human/agent participants in NomiBot SQLite schema v2. Rust commands perform writes, snapshots expose the resulting state, and each domain row/event commits transactionally. This is a local-first foundation only: hosted multi-user authorization and the Postgres service remain future work as directed by the owner.

## Phase 2 local task update

The first task slice adds project-scoped tasks and acyclic same-project dependencies in SQLite schema v3. Tasks support participant assignment, priority, a constrained status lifecycle, idempotent task commands, task-scoped correlation IDs, command causation IDs, and stable event IDs. Engine queries expose project task lists and task details.

SQLite schema v9 persists task hierarchy, execution attempts, due times, approval/child-wait states, worker leases, fencing generations, operation receipts, and revisioned JSON recovery checkpoints. Expired attempts can be reclaimed without changing their attempt IDs; stale workers cannot checkpoint or complete after a new generation takes ownership. The versioned `DispatchReadySubtasks` command atomically queues eligible agent-assigned children, respecting prerequisites and replay idempotency. Rust's `run_next_execution` claims an attempt, selects the assigned native or ACP runtime, and maps replies, handoffs, retryable failures, approval requests, and cancellation to durable task state. Parent attempts wait without leases while children or approvals are pending, then resume after approval or successful fan-in. Declines and child failures fail the supervisor; explicit cancellation stops active work and cancels unfinished descendants. Startup reconciles persisted approval decisions, while expired worker leases are reclaimed on the next claim. Snapshots expose attempt history and per-attempt events, not checkpoints or approval-grant contents. Hosts still own the worker loop and shutdown policy; UI clients do not orchestrate tasks. External tool side effects remain at-least-once.

## Phases 4–9 local update

This section is newer than the audit tables below and takes precedence over them. Versions: SQLite schema v14, command schema v5, event schema v7.

| Area | What exists now | Not there yet |
| --- | --- | --- |
| Artifacts | Bounded previews, recorded exports, project roles, blob recovery, and paired devices bound to the local owner (ADR 0016) | Per-person remote sessions |
| Plans and Studio | Plans with steps and deliverables, a Studio crew, adapters for text, slides, images, narration, and video, and revisions (ADR 0017) | A verified run with real media accounts |
| Reference organization | Optional example with four departments and two projects; any organization can be deleted (ADR 0018) | A run with real accounts |
| Automation | Interval, daily, event, and manual triggers with limits, approval, and catch-up; background workers in the desktop app and daemon (ADR 0019) | Local time zones for daily triggers |
| Shared crews | Signed packages with preview, versions, and remix credit (ADR 0020) | A hosted registry |
| Interface | Desktop app with five places (ADR 0024) | Visual review and mobile screens |

A project can have a type and one folder that its whole crew works in (ADR 0025). The desktop app asks for both on its New project page. An open project shows its chat beside its result and files; a plan waits for Start and can go on after it stops (ADR 0026). A person can run a code project and read its console (ADR 0027). On macOS, sites, pages, video, and sound show inside the project (ADR 0028).

The desktop app has one Studio, in Projects. Chats from the earlier Studio list are listed under the crew member they were with (ADR 0024).

## NomiBot

Repository: [triandamai/nomi-bot](https://github.com/triandamai/nomi-bot). The root README has an architecture overview; no `docs/` architecture or roadmap directory exists at this baseline.

| Area | Existing foundation | Boundary / gap relative to the mission |
| --- | --- | --- |
| Domain and wire types | `nomibot-core` has validated, explicitly versioned command/event envelopes and snapshots, agent profiles/templates, local organization/project types, project-scoped tasks/dependencies, and durable execution-attempt state including approval/child waits. | `AgentTemplate` and `AgentProfile` are not yet a versioned reusable-definition/runtime-instance relationship. Studio project sessions in the desktop remain client state, separate from the durable project domain. |
| State and persistence | `nomibot-engine` applies commands and coordinates runtime behavior; `nomibot-storage` provides SQLite, WAL, FTS5, vector BLOB similarity, migrations, a durable event table, and repositories. SQLite schema v9 stores local org/project/task data, task and execution operation receipts, attempts, leases, retry due times, checkpoints, parent/child tasks, and versioned event/correlation/causation metadata. | This is local mode, not hosted multi-user storage. Idempotency receipts cover task and execution state operations; external tool effects are not exactly-once. A long-running worker loop and centralized retry policy remain future work. |
| Runtime and delegation | `nomibot-agent` supports native and external CLI/ACP runtimes, including Claude Code, Codex, Gemini, Antigravity, OpenCode, Pi, and other adapters; turn results include approval, clarification, handoff, and cancellation states. Named crew delegation, fan-out/fan-in, supervisor stop, and ephemeral subagents are documented in the root README. Rust now claims task attempts, selects the assigned runtime, translates handoffs into durable child tasks, and coordinates retry, approval, cancellation, and restart recovery. | Hosts invoke the one-at-a-time `run_next_execution` API and own worker lifecycle/concurrency. Runtime/provider account distinctions should be preserved and made explicit rather than flattened. |
| Providers | `ProviderKind` identifies provider families; SQLite stores separate `ProviderAccount` records with account IDs, endpoints, default model IDs, auth method, and credential references. `Model` descriptors are provider-scoped, while `AgentRuntimeKind`, `AcpFlavor`, and `AgentRuntime` remain the separate runtime adapter boundary. Existing commands and snapshots keep `ProviderConfig` as a compatibility projection. Desktop and daemon use the OS credential manager through `KeyringSecretStore`; provider secrets are not stored in SQLite or event payloads. | Provider-family persistence, model catalogs, health/error handling, model selection, and retry are implemented. The legacy desktop editor remains one-account-per-provider-family; multi-account selection is a Phase 7 client gap. CLI auth badges are local signals and Antigravity status is CLI-managed, not provider-validated. Feature-level model capability negotiation is intentionally deferred to Phase 4 (ADR 0012). |
| Tools and safety | `nomibot-plugins` has built-in and custom tools, scoped MCP, WASM and confined script adapters, skills, context/memory registries, permission checks, approvals, and secret-store interfaces. The tool registry now exposes explicit capability bindings; `code.execute` and `code.repository` are backed by built-ins while unimplemented IDs report unavailable. Storage has per-agent SQLite table sandboxing. | Broader capability adapters and per-execution filesystem/network/shell isolation still need integration. Capability metadata does not grant authority. Treat imported skills, templates, and plugins as untrusted input. |
| Memory and workflows | Memory CRUD and retrieval, context compaction, chat episodes, Scout routines/follow-ups, and versioned workflow graphs/runs are present. | No organization/project sharing policy for context and memory; no unified project artifact provenance or task-level run graph. |
| Clients and operations | Native GPUI desktop, Rust daemon/host gateway, and a separate mobile Rust SDK/FFI plus Compose Multiplatform companion app. | Clients must remain projections/command issuers; any new org/project/execution rules belong in Rust, not in independently implemented UI logic. |
| Artifacts / Studio | Chat content blocks, preview UI, and local Studio project-session UX exist. Schema v7 stores project-scoped artifact metadata, immutable versions, ownership, provenance, input lineage, and version-scoped human review records; bytes are content-addressed files outside SQLite/event payloads and reads verify SHA-256. Versioned engine commands and snapshots expose bounded artifact creation/revision/download and approval request/resolution. | Engine/storage verify project membership against caller-supplied participant IDs but do not authenticate them; do not expose these commands to remote callers until gateway identity is bound to a trusted member. Participants currently share the same read access; role-specific policy, garbage collection, preview/export metadata, and creative workflows remain open. |

The core crate boundaries, provider abstraction, and desktop/remote-client wire types are valuable assets. Avoid moving these wholesale or coupling product concepts directly into UI state.

## Nomi v2

Repository: [triandamai/nomi-v2](https://github.com/triandamai/nomi-v2). Its root README is intentionally brief; the substantive architecture is documented in `AGENTS.md`, `backend/`, `docs/superpowers/`, `docs/ux/`, `eval/`, `native/`, and the frontend project directories.

| Area | Existing foundation | Boundary / gap relative to the mission |
| --- | --- | --- |
| Product and organizations | Rust backend and API with PostgreSQL; organization/membership concepts, org-scoped permissions and onboarding, sessions, project/member APIs, and web/desktop/mobile client work. | Organization is not the same as Department, and the existing data model is not yet the requested organization-wide AI-workforce domain. Audit exact production tables and routes before any reuse. |
| Project and collaboration UX | Project records and project members/issues/activity/files, project runtime and sandbox, session/project links, presence, and detailed UX flow contracts. | Existing projects are geared toward building/deploying apps. Map these to shared workspaces/context and artifact/task needs; do not create a parallel project system in NomiBot or assume every legacy project is a workforce project. |
| Agent intelligence | Rust `SubAgent` engine, specialist agents (including planning, coding, design, inspection, money, workspace, health, reminders, files), dynamic agent definitions, per-agent tools/context, system souls/personality, crew notes, delegation strategies, supervisor, and agent activity/status. | The implementation is coupled to v2's turn engine, Postgres data, server routes and product schema. Preserve reusable definitions and behavior as data/contract where possible; avoid running a second orchestrator. |
| Creative production | Design briefs, directions, design artifacts, previews/drafts, feedback, approvals, handoffs/reviews; design/image/video/deck skills and external production tools. | Valuable Studio intelligence, but artifacts are feature-specific today. Generalize through NomiBot's capability/artifact contract only where the existing flows demonstrably fit; preserve intermediate review cycles. |
| Memory and evaluation | PostgreSQL/pgvector memory, episodes/summaries, user personality history, agent events, and an isolated evaluation harness with mock/live runs and baselines. | Map memory ownership and retention into org/project policy; retain eval prompts/rubrics and outcomes as fixtures/data only where license allows. |
| Provider/runtime and security | Provider/model settings, connected provider accounts, CLI runtimes, scoped tools/permissions, project sandboxes, approval flows, encrypted server settings, and audit-related events. | Similar concepts are implemented differently from NomiBot. Use one canonical execution/security implementation; explicitly map credentials and grants, never transfer them when importing/remixing. |
| Frontends and relay | Legacy and new SvelteKit frontends, desk, native KMP clients, and a separate Rust relay/server/backend ecosystem. | Large overlapping product surfaces and deployment/runtime choices create duplication risk. Keep only the chosen client surfaces active and route them through one domain API. |

The most reusable v2 intelligence is its agent/crew configuration, personality/soul content, specialization and delegation strategy, project context conventions, creative review steps, UX flows, and evaluation fixtures. Preserve these as versioned configuration/data, not by copying the v2 application or making its turn loop a second source of execution truth.

## Reuse and migration matrix

| Nomi capability | Preferred source | Plan |
| --- | --- | --- |
| Deterministic commands, events, snapshots, SQLite, execution, MCP, skills, routines, runtime adapters, mobile wire contracts | NomiBot | Extend in place with versioned organization/project/task/execution/artifact types and compatible migrations. Keep business rules in Rust. |
| Agent personalities / system souls, specialist role definitions, crew composition, delegation policy, design/review playbooks | Nomi v2; NomiBot `AgentTemplate` | Map into versioned, declarative definitions, extending `AgentTemplate` where it fits. Keep existing `AgentProfile` as the local runtime config until a concrete definition/instance split is required. Keep execution, task state, and permission enforcement in NomiBot. |
| Organization, department and project concepts | Both; v2 has existing org/project data, NomiBot owns execution | Map schema and semantics before migrating data. Preserve stable IDs/ownership/history where possible. Avoid an independent “v2 projects” and “Bot projects” split. |
| UI, onboarding, Studio and project collaboration flows | Nomi v2 and NomiBot desktop/mobile | Reuse user journeys and interaction patterns selectively. Choose a canonical product shell/API per client; do not duplicate orchestration in clients. |
| Existing stored orgs, projects, users, connected providers, agent configs, memory, and artifacts | Nomi v2 operational data | No bulk migration in Phase 0. Define export/import mapping, data ownership, deletion/retention, and a dry-run reconciliation before any import. Credentials require fresh connections/re-consent. |
| Commercially distributed or hosted implementation | Target integrated product/new Rust backend: MIT, per owner direction | Existing NomiBot is PolyForm Noncommercial and Nomi v2 is Elastic License 2.0. The target license does not automatically relicense existing source; verify contributor/copyright provenance and secure necessary rights before changing notices or redistributing reused code. |

## Baseline and evidence

- NomiBot Rust workspace test suite: passed at audit baseline (90 tests); result is recorded in `docs/progress/implementation-log.md`.
- NomiBot mobile Rust workspace tests: passed at audit baseline (8 remote-client integration tests and 4 FFI tests; doc/unit targets also completed).
- NomiBot Kotlin host tests / Kover: blocked before test execution because Android SDK location is not configured (`ANDROID_HOME` or `mobile/local.properties`).
- Nomi v2 test suites: no baseline result. GitHub Actions runs for the pinned commit were cancelled before test steps (including backend jobs); the repository is not attached as a Delta worktree. Its backend tests require its own workspace and, for database-backed suites, PostgreSQL/MQTT services. A local suite run still needs an attached checkout and documented setup.
- `cargo-deny` is not installed in this environment; no exhaustive third-party dependency license report has been generated. Add that to Phase 0 follow-up after tool availability is resolved.
- A host-target `cargo metadata` inventory found license expressions for all 588 resolved NomiBot Rust registry packages (zero missing). This is metadata coverage only—not an all-platform SBOM, policy compatibility decision, or review of NomiBot mobile/Nomi v2 dependencies.
- GitHub Actions on the pinned Nomi v2 commit showed Backend, Desk, Frontend (new), Native, and Relay workflows cancelled; backend jobs had no test steps. Treat the v2 test baseline as unknown, not passing.
- The NomiBot workspace test command emitted existing warnings for deprecated `libc::uint32_t` aliases in vendored `xattr` and future-incompatible `block` / `proc-macro-error2` dependencies; tests still passed.
