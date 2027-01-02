# Nomi organization platform implementation roadmap

This is the active task tracker. Phase status changes only when its acceptance criteria are met and evidence is entered in `docs/progress/implementation-log.md`. Checkbox completion means the task is verified, not merely designed. Cross-phase tasks are tracked here and linked from each milestone's implementation work.

## Phase 0 — Audit and baseline

**Status: In progress.** Repository inspection, architecture/reuse recommendations, target MIT license direction, and Postgres-backed Rust service direction are documented. The owner directed proceeding with Phase 1 local-mode work while the Nomi v2 test baseline, exhaustive dependency/license report, and source-rights provenance remain open; these still block claims of complete audit or any relicensing/redistribution, not local implementation under current notices.

- [x] P0.1 Inspect NomiBot architecture, clients, commands/events, persistence, runtimes, tools, memory/workflows, tests, dependencies and license.
- [x] P0.2 Inspect Nomi v2 architecture/docs and map org/project, agent/crew, creative, memory, provider and evaluation assets.
- [x] P0.3 Write current-state inventory, reuse/migration matrix and target architecture.
- [x] P0.4 Propose repository responsibilities and a no-duplicate-orchestration integration boundary.
- [x] P0.5 Complete NomiBot Rust desktop/engine workspace test baseline and record failures/output.
- [x] P0.6 Run mobile Rust SDK/FFI tests and record result.
- [x] P0.7 Attempt required Kotlin host test/Kover baseline; blocked because Android SDK is not configured. Re-run when `ANDROID_HOME` or local SDK configuration is available.
- [ ] P0.8 Run Nomi v2 baseline suites from an attached checkout with its documented services/credentials; latest pinned-commit GitHub Actions runs were cancelled before any test steps, so they provide no pass/fail baseline.
- [x] P0.9a Inventory host-target NomiBot Rust dependency license metadata: 588 resolved registry packages, zero missing license expressions.
- [ ] P0.9b Produce an exhaustive all-platform dependency/license compatibility report and SBOM across NomiBot desktop/mobile and Nomi v2 Rust/frontend/native workspaces. `cargo-deny` and `cargo-about` are not available; choose approved tooling and inspect unusual license expressions.
- [x] P0.10 Record the requested MIT target license and Postgres-backed Rust service for shared org/project data; keep NomiBot SQLite as local/standalone mode.
- [ ] P0.11 Verify contributor/copyright provenance and secure rights to relicense reused NomiBot/Nomi v2 source before changing existing license notices or distributing the combined product.

**Exit criteria:** inventory and baseline results are complete; NomiBot is selected as the only execution authority; Nomi v2 CI baseline is run; an approved dependency/license report and source-rights audit support the MIT target; Phase 1 persistence/deployment is recorded and approved.

## Phase 1 — Organization and projects

**Status: Complete in local mode.** NomiBot local mode now persists the first organization/project domain. The user has directed that the shared Postgres Rust service be provided later; this phase does not invent a second backend or claim hosted multi-user authorization. The service must later reuse these Rust command/domain rules, with Postgres as the shared source of truth.

- [x] P1.1 Inspect existing command/event, snapshot, SQLite migration, runtime-agent, and template/export boundaries.
- [x] P1.2 Record the Phase 1 local-mode and future-service boundary in ADR 0003.
- [x] P1.3 Define backward-compatible, explicitly versioned organization/department/project/context/participant types and wire commands.
- [x] P1.4 Add SQLite schema v2 for local organization membership, departments, projects, per-project context revisions, and agent participants.
- [x] P1.5 Implement transactional Rust commands/events and query snapshots; persist entity change and event atomically.
- [x] P1.6 Reuse `AgentTemplate` as portable definition and existing persisted `AgentProfile` as local runtime agent; link agents to departments/projects without duplicating definitions.
- [x] P1.7 Test migration from schema v1, transaction/event atomicity, project isolation/context revision conflicts, and command/event backward-compatible serde.
- [x] P1.8 Demonstrate the local vertical slice through command dispatch and snapshots; document that multi-user Postgres sharing awaits the future Rust service.
- [x] P1.9 Verify project-scoped task/execution isolation after Phase 2 introduces durable tasks and executions. The same agent working in two projects never receives the other project's context or results.

**Exit criteria:** local NomiBot can create an organization with its local owner, departments, multiple independent projects, project context and human/agent participants; restart preserves them; queries cannot mix project data; schema-v1 databases migrate safely. These local criteria are implemented. Hosted membership authorization and Postgres deployment remain future-service work.

## Phase 2 — Execution engine

**Status: Implemented locally.** ADRs 0004–0006 define project-owned task state, durable execution-attempt persistence, and delegation hierarchy; ADR 0008 defines runtime outcome orchestration. Rust can claim work, invoke the assigned agent runtime, and durably map replies, handoffs, retries, approvals, cancellation, and recovery into task state. Hosts call the Rust `run_next_execution` worker entry point; no UI-owned scheduler is introduced.

- [x] P2.1a Define task status transitions, assignment, priority, same-project dependencies, and idempotent task commands.
- [x] P2.1b Define event IDs, task correlation IDs, command causation IDs, and schema-v3 migration behavior.
- [x] P2.1c Add project task creation, assignment, dependency, and status commands with atomic event/receipt writes.
- [x] P2.1d Add task list/detail snapshots and project-isolation tests.
- [x] P2.2a Define execution-attempt state and migrate SQLite schema v3 to v4.
- [x] P2.2b Persist idempotent queue, lease claim/reclaim/renewal, and attempt completion operations with fencing generations.
- [x] P2.2c Persist revisioned recovery checkpoints and correlated execution events atomically.
- [x] P2.3 Implement sequential and parallel delegation, supervisor and hierarchical sub-agent flows through the durable task queue. Ready agent-assigned children are scheduled atomically, and completing a prerequisite dispatches newly-ready siblings; runtime handoff remains P2.4.
- [x] P2.4 Implement handoff, retry/backoff, cancellation, approval gates and restart recovery.
- [x] P2.5a Add deterministic tests for task-command duplicate delivery, dependency failure, and project scope.
- [x] P2.5b Add deterministic fake-runtime tests for crash/reclaim and cancellation races after execution attempts exist.
- [x] P2.6a Expose task list/detail snapshots and event projections for clients.
- [x] P2.6b Expose execution snapshots and event projections for clients.

**Exit criteria:** tasks execute through Rust-owned agent runtimes; durable attempts, handoff, approval, cancellation, and retry state can be inspected and recovered after restart without UI-owned orchestration. External tool effects remain at-least-once unless a capability provides its own idempotency. The desktop app and daemon now run a worker loop (ADR 0019). Organization-configurable retry policies remain follow-up work.

## Phase 3 — Provider ecosystem

**Status: Complete locally; live provider verification remains for maintainers.** The provider/account/model/runtime boundary and secret contract are documented in ADRs 0007, 0009 and 0010; model-discovery scope is clarified by ADR 0012. Multi-account persistence and account IDs are supported by Rust storage/commands; the legacy desktop editor remains one configured account per provider family, with a full multi-account selector tracked in Phase 7.

- [x] P3.1 Inventory existing provider implementations and authentication storage.
- [x] P3.2 Model Provider, ProviderAccount, Model and Runtime separately; define secret redaction/encryption contracts.
- [x] P3.3 Verify Anthropic, OpenAI, Gemini, OpenAI-compatible, Ollama and LM Studio protocol paths with mocked HTTP tests.
- [x] P3.4 Verify documented Claude Code and Codex authentication/runtime flows; test Antigravity against official CLI documentation and mock invocation only.
- [x] P3.5 Add provider model discovery, endpoint/runtime health signals, model selection and error/retry tests. Feature-level capability negotiation moves to Phase 4 under ADR 0012 to avoid inferring support from model names.
- [x] P3.6 Document subscription-vs-API access and provider terms; never bypass authentication or usage restrictions.

**Exit criteria:** provider accounts, runtime identity, and model identity are separate; credentials stay in protected host storage; model catalogs, retries, and local auth signals are explicit without claiming provider-side validation. Provider feature capabilities are negotiated by Phase 4 adapters, not guessed from model names.

## Phase 4 — Capability and artifact system

**Status: Complete in local mode.** Previews, exports, role policy, blob recovery, and the binding of paired devices to the local owner are in ADR 0016. Per-person sessions need the future shared service.

- [x] P4.1 Define the Rust capability registry over existing tool/plugin/MCP/skill infrastructure. Explicit trusted bindings are in ADR 0013.
- [x] P4.2 Add the initial capability ID vocabulary: `code.execute`, `code.repository`, `research.web`, `document.create`, `presentation.create`, `image.generate`, `video.generate`, `audio.generate`, `media.edit`, `browser.automate`. Unbacked IDs correctly report unavailable until adapters exist.
- [x] P4.3 Add artifact metadata, storage references, project ownership, immutable versions, provenance and input relationships. Schema v6 stores metadata and emits metadata events; see ADR 0014.
- [x] P4.4 Keep binary assets outside the event log using content-addressed files and verify hashes on reads.
- [x] P4.5a Persist one human review request per artifact version; only a distinct human project member may resolve it. Record request and decision events without review-note contents; see ADR 0015.
- [x] P4.5b Add preview and export metadata.
- [x] P4.6 Require project participation for artifact creation, revision, listing, metadata reads and content reads; test denial for nonparticipants.
- [x] P4.7 Define role-specific access/approval policy and complete artifact crash-recovery/orphan-blob tests.
- [x] P4.8 Surface artifact create/revision/content-download and review request/resolution through versioned engine commands; expose project/artifact/version/review snapshots. Binary commands are bounded at 4 MiB. The gateway refuses paired devices that act as anyone but the local owner.

**Exit criteria:** agents can produce durable, reviewable artifacts with safe binary storage and traceable lineage; authenticated commands expose review, preview, and export workflows.

## Phase 5 — Creative Studio

**Status: Implemented; the live provider demo remains.** See ADR 0017.

- [x] P5.1 Map Creative Director, Presentation Designer, Visual Designer, Video Producer, Scriptwriter, Copywriter, Editor and Reviewer to template agents. The definitions were written for NomiBot; no Nomi v2 source was copied while P0.11 is open.
- [x] P5.2 Implement document, presentation, image, video, audio, social content and campaign artifact workflows through adapters.
- [x] P5.3 Support intermediate artifacts, revisions, previews, review and approval.
- [x] P5.4a Add fake-adapter end-to-end tests for every category, and assemble a real video with local ffmpeg.
- [ ] P5.4b Run one demo with a real image and narration account. No credentials are available here; the maintainer will run it.

**Exit criteria:** a Studio project can create, revise, preview, approve and export one of each initial artifact category; no provider keys in prompts/logs/events.

## Phase 6 — Community-ready reference organization

**Status: Implemented; the run with real accounts remains.** The milestone is for every user-created organization, not a privileged internal Nomi team. See ADRs 0011 and 0018. The current PolyForm Noncommercial license does not grant unrestricted commercial use; licensing and contributor provenance require a separate maintainer decision before making broader licensing claims.

- [x] P6.1 Provide an optional, removable reference organization with example Engineering, Product, Creative and Marketing departments and versioned agent/crew templates.
- [x] P6.2 Provide reusable “Build a product” and “Launch a product” example projects, including backlog, review, research, presentation, video and campaign work.
- [x] P6.3 Verify the same capabilities work for user-created organizations without maintainer-only flags, seeded credentials or private account access.
- [x] P6.4 Share project context and artifacts only through explicit participant and policy scopes; imported examples inherit no credentials, memory or permissions.
- [x] P6.5a Run a restart-resilient end-to-end demonstration using disposable local data and a scripted model.
- [ ] P6.5b Repeat it with user-owned provider accounts (maintainer).

**Exit criteria:** any user can create an organization, optionally load the reference templates, and run the cross-team demo with their own accounts; no internal-only path is required.

## Phase 7 — Unified product interface

**Status: Implemented on desktop; visual review and mobile screens remain.** See ADR 0021.

- [x] P7.1 Map existing Nomi v2 user journeys and NomiBot desktop/mobile surfaces to Overview, Projects, Teams, Agents, Studio, Automations, Discover and Settings.
- [x] P7.2 Define Rust-owned command/query/event contracts for every screen.
- [x] P7.3 Implement project activity, agent status, task progress, approval queue, execution timeline and artifact browsing.
- [x] P7.4 Add simple natural-language assignment and advanced orchestration inspection.
- [ ] P7.5 Verify UX and accessibility in applicable desktop/mobile viewports. Automated tests draw every desktop page in both themes, press the main shortcuts, and check text contrast. Nobody has looked at the pages, and tab order and screen readers are unverified.
- [x] P7.7 Replace the simulated sign-in and demo content with a local name and a start page of real work (ADR 0022).
- [x] P7.8 Make crew members from a description, with Scout choosing the specialist they are built on (ADR 0023). Desktop only.
- [x] P7.9 Group every page into Home, Projects, Crew, Discover, and Settings, with one Studio (ADR 0024). Desktop only.
- [ ] P7.6 Add mobile screens for the organization commands and snapshots.

**Exit criteria:** users manage projects and workforces, not separate chatbot sessions; UI cannot bypass server-side authorization.

## Phase 8 — Automation

**Status: Complete in local mode.** See ADR 0019.

- [x] P8.1 Map existing Scout/routines/workflow runs to task/execution state.
- [x] P8.2 Add scheduled and event-triggered project workflows with limits, retries, recovery and notifications.
- [x] P8.3 Add approval policies and safe handling of missed/duplicate triggers.
- [x] P8.4 Test schedule restart, retry exhaustion, cancellation and approval resumption.

**Exit criteria:** automations resume safely after service restart and obey execution limits and approval policy.

## Phase 9 — Ecosystem

**Status: Complete with a local catalog.** A hosted registry needs the future shared service. See ADR 0020.

- [x] P9.1 Define signed/versioned import/export schemas for agents and crews, including compatibility metadata.
- [x] P9.2 Add preview, remix, version history, discovery and publishing flows.
- [x] P9.3 Ensure imports/remixes never inherit credentials, personal memory or permissions.
- [x] P9.4 Add malicious/untrusted package, schema compatibility and migration tests.

**Exit criteria:** definitions can be safely shared/remixed while each receiving organization explicitly grants its own accounts and capabilities.

## Phase 10 — Project workspace

**Status: In progress.** The project page works; P10.18e, P10.18h to P10.18k, and runs with real accounts remain. Opening a project should show chat beside the result, with every crew member working on the same files. A box is ticked only after its tests pass.

Project type and shared folder (engine, ADR 0025):

- [x] P10.1 Save a type (game, app, website, software, presentation, video, design, document) and one folder with each project. Projects made earlier keep working as before.
- [x] P10.2 Make a new folder for a project, or use one already on the computer. Refuse unsafe folders and folders another project uses.
- [x] P10.3 Run every project task in the project's folder, and stop with a clear reason when it is missing.
- [x] P10.4 Keep confined agents inside the folder even when it contains links, and stop paired devices from choosing folders on the host.
- [x] P10.5 Give projects made in the desktop app a shared folder.

New project screens (desktop):

- [x] P10.6 Choose Code or Creative, then the type, name, and folder.
- [x] P10.7 Start a project from a Git repository.

Project workspace (desktop):

- [x] P10.8 Show chat on the left, with a bar to resize it, and the result on the right.
- [x] P10.9 Show plans, progress, approvals, and problems as messages in that chat.
- [x] P10.10 Preview tab for the newest result: text and images show inside the app.
- [x] P10.10b Show slides one page at a time in the Preview tab, and play video and sound in the person's own player, also before approving them.
- [x] P10.10c Play video and sound inside the Preview tab on macOS. Windows and Linux open the person's own player.
- [x] P10.11 Code tab with a file list and a read-only viewer; a Files tab for creative projects.
- [x] P10.12 Run and stop code projects, with a console, and open them in the browser.
- [x] P10.12b Show a running website or a plain page inside the Preview tab on macOS. Windows and Linux open the browser.

Working with a plan:

- [x] P10.13 Change a plan before it starts.
- [x] P10.14 Try again, continue, or switch model after a step stops.

Matching the updated design (desktop):

- [x] P10.15 Rebuild the project page to the design: two panels, a readable request, step states, approval and changes in the chat, undoing plan changes, what to do next, a list of slides.
- [x] P10.16 Let a person choose a folder for a project made before projects had one.
- [x] P10.20 Start with one message: it makes the project, opens the chat beside the result, and puts the crew to work. The type, name, and folder choose themselves (ADR 0029).
- [x] P10.21 No Start press and no approval of finished files. Later messages change the file, and requests in one folder take turns.
- [x] P10.22 Let Claude Code, Codex, and Gemini save files in the project folder. Tested by their launch options only, not with real accounts.
- [x] P10.23 Start a project from the box on Home too. Questions go to the Crew page through a link under it.
- [x] P10.17 Projects page grouped into Code and Creative, opening straight to the work. Older projects without a type are listed last.
- [x] P10.18a Threads page with every conversation in one list, and Projects renamed to Studio (ADR 0030).
- [x] P10.18b Library page: everyone in the crew, how they work, what runs them, and a thread with any of them.
- [ ] P10.18i Connectors in the Library (Google Drive, Gmail, Slack, and others). Needs a browser sign-in, which Nomi does not have yet.
- [ ] P10.18j Choose whom Nomi may pick for work. Project plans need fixed roles today, so turning someone off would break them.
- [x] P10.18c Workflows as its own place: write, run, watch, stop, and answer (ADR 0031).
- [x] P10.18f Workflows that start on a schedule, with on and off (ADR 0032).
- [x] P10.18g Waiting workflows and failed scheduled ones on Home.
- [ ] P10.18h Workflows that start when something happens, such as a new file in a folder.
- [x] P10.18d Usage page: requests by day, by crew member, and by what ran them.
- [ ] P10.18k How much is left on each plan, a warning at 80%, and finishing on this computer when a plan runs out. No connected app tells Nomi its limits today.
- [ ] P10.18e Settings pages and the rest of Home from the design. Then number the shortcuts in menu order.
- [x] P10.19 Ask one crew member directly from the project chat. They see the last three results, and only the project's own crew can be asked.

**Exit criteria:** a person can create a code or creative project, choose where its files live, and take it from request to approved result without leaving the project screen.

## Per-milestone operating checklist

For every task beyond Phase 0: inspect the implementation, identify reusable pieces, publish a concise design and acceptance criteria, write failing tests first, implement the smallest complete vertical slice, run relevant tests/static analysis after the final edit, update docs/roadmap/progress, demonstrate behavior, and list remaining limitations. A phase remains open when any acceptance condition is not verified.
