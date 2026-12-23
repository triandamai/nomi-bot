# ADR 0003: Build the Phase 1 organization slice in NomiBot local mode

- **Status:** Accepted for the Phase 1 vertical slice.
- **Date:** Phase 1 start.
- **Decision owner direction:** Proceed with Phase 1; the shared Postgres service will be provided later in Rust.

## Context

NomiBot currently has a versioned SQLite schema at version 1, a Rust command/event engine, and gateway/desktop/mobile clients. It has no hosted Rust service. The agreed target is a small future Rust backend with Postgres as canonical shared organization/project storage. Implementing that service now would exceed the requested Phase 1 scope and preempt the backend the owner plans to provide.

The current code already has `AgentTemplate` for portable agent configuration and `AgentProfile` for persisted local agent/runtime configuration. Creating parallel definition/template types during the first organization slice would duplicate existing concepts.

## Decision

1. Implement the first organization, department and project vertical slice inside NomiBot's Rust core/engine/storage using a forward-only SQLite v2 migration. This exercises the existing local-first application without creating a new server or adding a database dependency.
2. Treat this as local-mode persistence only. It is not a claim that multi-user organization sharing or server-side authorization is complete.
3. Keep Postgres as the future service's canonical shared store. That service must reuse the same domain/command rules; it must not introduce a parallel orchestration state machine or dual-write shared organizations to local SQLite.
4. Give each local organization a stable local owner membership. All local commands execute under the trusted host user; membership/invite authorization across multiple remote users belongs to the future service boundary.
5. Store project context independently by project with a monotonic revision and optimistic conflict check, so projects cannot accidentally share or overwrite context.
6. Reuse `AgentTemplate` as portable configuration and `AgentProfile` as a local runtime participant. Project/department memberships refer to existing agent IDs; do not split/migrate agent storage in this slice.
7. Persist new domain rows and their corresponding events transactionally. Add explicit schema versions to command/event envelopes with defaults that read legacy payloads as version 1.
8. Keep current repository license notices unchanged. The requested MIT target is not applied to NomiBot files until contributor/copyright provenance is verified.

## Consequences

- This Phase 1 slice is useful and restart-safe in the existing local application, but cannot provide cloud collaboration until the Postgres Rust service exists.
- The local owner ID is a local principal, not a remote identity provider claim. The future service must authorize requests before dispatch and provide a trusted principal context.
- SQLite v2 is not the future Postgres migration. The shared-service schema and migration must be authored and tested when that backend is provided.
- Event persistence can be made atomic with new domain writes, but command idempotency, correlation/causation, durable task execution, retries, and recovery remain Phase 2.
- Existing v1 databases and serde command/event clients must continue to work.

## Acceptance criteria

- A v1 database opens and migrates to v2; representative existing agent and event rows remain available.
- Rust commands can create organizations/departments/projects, set project context by revision, and add organization members and existing agents as participants.
- Projects and their context remain independent; a stale context revision fails with a conflict.
- Every successful domain write commits its event in the same SQLite transaction; failed writes leave no partial row/event.
- New command/event envelopes carry explicit schema versions, while legacy JSON without the field deserializes as version 1.
- Snapshots expose the local organization/project data needed by remote clients without placing domain logic in a client.
- Tests pass for the Rust workspace; no hosted multi-user capability is claimed.
