# ADR 0006: Phase 2 task delegation hierarchy

- **Status:** Accepted for the local delegation-graph slice.
- **Decision owners:** Nomi product maintainers.

## Context

Phase 2 has project-scoped tasks, dependency edges, and durable execution attempts, but no durable parent/child relationship for a supervisor to delegate work and collect results. Runtime-specific handoff records are not a substitute for project task identity or restart-safe inspection.

## Decision

Represent delegation using the existing task graph and durable execution queue:

- Sequential work uses `TaskDependency` prerequisites.
- Independent child tasks may execute in parallel.
- A child task records its `parent_task_id`; child creation is allowed only while the parent is in progress and within the same project.
- A parent cannot transition to succeeded until every direct child has succeeded. This supplies the durable supervisor fan-in invariant without another orchestration entity.
- A child cannot depend on an ancestor task, which would create a deadlock between prerequisite completion and supervisor fan-in.
- `DispatchReadySubtasks` atomically starts and queues every pending, agent-assigned child whose prerequisites have succeeded. Independent children enter the queue together for parallel worker claims. When a child succeeds, the same transaction automatically queues any newly-ready siblings, so sequential chains do not require a client to inspect or schedule the DAG. Human-assigned and unassigned children remain pending.

Add versioned `CreateSubtask` and `DispatchReadySubtasks` commands, a nullable `parent_task_id` task column, task-created event metadata, and task-detail snapshots that expose parent and child relationships. Dispatch writes each child status transition, execution-attempt row, events, and idempotency receipt in one transaction. Existing task commands remain valid at schema v3; hierarchy and dispatch commands require schema v4. New event payloads use event schema v5; older task-created events default to a root task. SQLite schema v5 migrates existing tasks with no parent.

## Alternatives considered

1. **Use only task dependencies for hierarchy.** Rejected: dependencies mean “must complete before this task starts”; they do not identify a delegated child or prevent a supervisor from completing while its children are unfinished.
2. **Reuse runtime delegation rows.** Rejected: they are ephemeral/runtime-specific and cannot provide project-scoped recovery or task snapshots.
3. **Add a separate delegation-plan/crew abstraction.** Deferred: parent linkage plus existing dependency edges covers this slice without duplicating tasks or collaboration strategies.

## Scope and consequences

- This establishes durable hierarchy, dependency-aware ready-child scheduling, and supervisor fan-in validation. It queues execution attempts but does not invoke an `AgentRuntime`; runtime handoff, retry/backoff, approvals, and task cancellation policy remain separate Phase 2 work.
- Parallel execution remains worker-controlled; multiple independent eligible tasks can be claimed, but this ADR does not claim exactly-once external effects.
- All hierarchy and prerequisite edges stay within one project.

## Acceptance criteria

- Existing schema-v4 tasks migrate with no parent and remain readable.
- A subtask can be created only for an in-progress parent in the same project and through an existing project participant assignment.
- Replaying a `CreateSubtask` command ID is idempotent; conflicting reuse is rejected.
- `DispatchReadySubtasks` is atomic and idempotent; it queues only agent-assigned children whose prerequisites succeeded.
- Succeeding a prerequisite automatically dispatches newly-ready agent-assigned siblings within the parent transaction.
- Parent/child relationships are exposed by task detail, and a parent cannot succeed before all children succeed.
- Independent child attempts can be claimed by separate workers concurrently; each worker must finish the attempt it owns.
- Existing dependency cycle and prerequisite gating behavior remains unchanged.
