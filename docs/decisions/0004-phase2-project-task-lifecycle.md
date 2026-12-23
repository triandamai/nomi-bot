# ADR 0004: Phase 2 project task lifecycle

- **Status:** Accepted for the first Phase 2 vertical slice.
- **Decision owners:** Nomi product maintainers.

## Context

Phase 1 introduced projects, participants, and shared context in the Rust core and local SQLite store. Phase 2 needs durable work items that can later be executed, delegated, resumed, and inspected. Existing `delegations`, routine runs, and workflow runs are runtime-specific records; they do not provide project ownership, a stable user-facing lifecycle, or task dependencies. Reusing them would conflate a task with one way of executing it.

## Decision

Add a distinct Rust `Task` and `TaskDependency` domain scoped to a project. Task assignment references an existing project participant rather than creating a second agent or membership abstraction. Store task state, dependencies, task-command receipts, and event metadata in SQLite schema v3 for local mode.

The first slice supports task creation, assignment, dependency creation, status transitions, and project/task snapshots. Dependencies must remain inside one project and form an acyclic graph. A task can enter `in_progress` only after all prerequisites succeed. Task commands use the existing command ID as an idempotency key: an identical retry returns the original result without another event; reusing that ID with a different payload conflicts.

The initial status transitions are `pending` → `in_progress` or `cancelled`, then `in_progress` → `succeeded`, `failed`, or `cancelled`. Terminal tasks cannot be reopened by a status command; any future retry policy will create explicit execution attempts rather than reopening a completed task.

Each persisted event receives a stable event ID. A new task starts a correlation with its task ID; later task events retain that correlation ID and record the causing command ID. Existing v1/v2 event rows remain readable and receive stable legacy event IDs during migration.

## Alternatives considered

1. **Reuse `delegations` or `workflow_runs`.** Rejected: these record execution mechanisms, lack project task semantics, and cannot represent a task before or across execution attempts.
2. **Start with an execution lease/attempt system.** Deferred: recovery and duplicate side-effect handling need a durable task contract first. Leases and attempts will be a separate P2.2 vertical slice.
3. **Build the task service directly on Postgres.** Deferred: the user requested that the small Rust backend be provided later. Local SQLite remains the first implementation; the command/domain boundary must be reusable by that service.

## Scope and consequences

- This is a local task-management slice, not the complete execution engine.
- It does not claim runtime dispatch, parallel/supervisor delegation, execution retries, approvals, cancellation races, or crash recovery.
- The local organization owner remains the only authenticated human identity in this slice. Hosted authorization remains future backend work.
- P2 remains in progress until durable execution attempts and restart recovery are demonstrated.

## Acceptance criteria

- Schema v2 databases migrate to v3 without losing events; legacy event IDs are deterministic and new event IDs are unique.
- Task mutations and their event plus idempotency receipt commit atomically.
- Replaying a task command ID with the same payload does not mutate state or append another event; a different payload conflicts.
- Assignments and dependencies cannot cross project boundaries; dependency cycles and invalid status transitions are rejected.
- Engine command dispatch and snapshots demonstrate independent task state for multiple projects.
