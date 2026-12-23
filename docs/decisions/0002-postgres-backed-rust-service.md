# ADR 0002: Use a Postgres-backed Rust service for shared Nomi organizations

- **Status:** Accepted direction.
- **Date:** Phase 0 follow-up.
- **Decision owner direction:** Use Postgres for shared organization/project data and provide a small backend later using Rust.

## Context

NomiBot is a standalone, local-first Rust engine that currently persists to SQLite. Nomi v2 is a separate Rust-backed product with PostgreSQL-based service data. The target Nomi platform requires organizations and projects to share context, tasks and deliverables across members and clients, with durable execution after restarts.

## Decision

1. Shared organization/project state will be stored in Postgres behind a small Rust service.
2. The Rust service will host or reuse NomiBot's command/event and execution core. It is an API/deployment boundary, not an independently implemented orchestration engine.
3. NomiBot's existing SQLite deployment remains supported as standalone/local mode. A shared organization must not have two writable sources of truth in SQLite and Postgres.
4. Web, desktop and mobile clients use the service's versioned commands, queries and events for shared org/project state. Any future offline cache/outbox is a projection and replay mechanism, not an alternate business-logic implementation.
5. The service and new integrated product target MIT. Existing source licenses remain as-is until contributor/copyright provenance and the authority to relicense are checked.

## Consequences

- Phase 1 should begin with the smallest Rust hosting/API seam around NomiBot, not a new frontend-owned or v2-owned orchestrator.
- Postgres migrations, tenant isolation, command idempotency, event durability, leases/recovery, backup/restore and audit policies require tests before the service is production-ready.
- SQLite and Postgres need not be hidden behind a premature, universal ORM. Define only the seam needed for local mode and the shared service.
- Existing Nomi v2 users/projects/agent configurations are not imported automatically. A later, reviewed migration must preserve ownership and never copy credentials or permission grants.
- No code is moved or relicensed by this ADR. The MIT target is not a substitute for verifying rights to all reused code and dependencies.

## Follow-up

- [ ] Define API, command/event envelopes, and the minimal Rust service crate/process boundary.
- [ ] Choose whether server execution runs in-process with the service or through a Rust worker that uses the same NomiBot core; do not duplicate domain rules either way.
- [ ] Specify Postgres schema/migration strategy and SQLite local-mode compatibility in Phase 1.
- [ ] Complete source contributor/copyright provenance before any license-file change or cross-repository source redistribution.
