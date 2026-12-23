# ADR 0001: Keep execution in NomiBot; import Nomi v2 intelligence as data

- **Status:** Accepted direction; target license and deployment rights remain gated by provenance review.
- **Date:** Phase 0 audit.
- **Scope:** Initial integration boundary for NomiBot and Nomi v2.

## Context

NomiBot already owns a deterministic Rust command/event engine, SQLite persistence, provider/runtime adapters, tools/MCP/skills, delegation/workflows, approvals, memory, gateway/daemon, desktop and mobile remote clients.

Nomi v2 is a separate Rust/Postgres application with organizations, projects, specialist agents, dynamic agents, personality/souls, crews, delegation/supervisor behavior, project collaboration, Studio review flows, memory, and evaluation tooling. Its runtime, persistence, API, UI and data model are not the same as NomiBot's.

The repositories have different published licenses: NomiBot's workspace declares PolyForm Noncommercial 1.0.0; Nomi v2's root license is Elastic License 2.0. The latter restricts hosted/managed-service use. The desired product may require commercial and hosted distribution.

## Decision

1. NomiBot is the single execution-state and orchestration authority.
2. Nomi product concepts are implemented through Rust-owned, versioned domain commands/events and exposed through one canonical API to all clients.
3. Nomi v2 contributes reusable intelligence through explicit, versioned definitions and migration/export data: agent roles, personalities, crew strategies, creative review sequences, UX flows, and evaluation fixtures.
4. Do not run both turn engines as peers, duplicate task/project state, or port Nomi v2 product code wholesale.
5. Imported definitions carry no credentials, memory, provider account, plugin executable, or permission grant. Require preview/validation and explicit re-authorization by the importing organization.
6. Shared organization/project state will use a Postgres-backed Rust service, with NomiBot's SQLite mode retained for standalone/local use. The service should host/reuse NomiBot execution code rather than duplicate the engine; see ADR 0002.
7. The requested target license for the combined product/new backend is MIT. Do not change existing license notices or distribute reused source until contributor/copyright provenance and the necessary relicensing/redistribution rights have been verified.

## Alternatives considered

### A. Keep both applications and orchestrators, synchronize events

Rejected. Creates two sources of truth for task state, retries, approvals, identity, permissions and artifact provenance. Synchronization cannot reliably make command execution and recovery deterministic across both engines.

### B. Port all of Nomi v2 into NomiBot

Rejected. Duplicates or replaces large amounts of product/backend/UI code, increases schema migration risk, and ignores the value of NomiBot's existing client/runtime boundaries. It also does not resolve licensing.

### C. Replace NomiBot with the Nomi v2 backend

Rejected. Discards NomiBot's standalone local-first execution foundation, Rust command/event model, desktop daemon and remote-client SDK, contrary to the product mission's explicit reuse requirements.

### D. NomiBot execution + versioned v2 intelligence packages (chosen)

Recommended. Preserves current execution foundation, reuses v2's differentiating agent/crew knowledge without a parallel runtime, and makes migration/remixing explicit and testable. Requires a defined package format and license clearance before code/assets are redistributed.

## Consequences

- Organization/project/task/artifact semantics must be mapped before adding duplicate tables or APIs.
- Agent definitions become versioned configuration; running agent instances and executions remain runtime state.
- Existing v2 databases are not bulk-imported until owner, retention, credential and authorization mapping are approved.
- Phase 1 can design around Postgres-backed shared data; license/provenance remains a gate before source reuse or license-file changes.
- The repo architecture docs and roadmap track all follow-on tasks and evidence.

## Revisit when

Revisit if owner-approved licensing changes, the chosen deployment model requires an independent product API, or a supported export/import workflow cannot represent a v2 capability without moving its execution engine.
