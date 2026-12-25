# ADR 0005: Phase 2 durable execution attempts

- **Status:** Accepted for the first durable-attempt slice.
- **Decision owners:** Nomi product maintainers.

## Context

Phase 2 now has durable project tasks but no durable record for a runtime attempt. A task may later be delegated, retried, or resumed, so task status alone cannot identify which worker owns execution or which progress can be recovered after a crash.

## Decision

Persist a separate `ExecutionAttempt` per task run. The first attempt is queued only for an `in_progress` task; a task may have at most one queued or running attempt. Attempts move from `queued` to `running`, then to `succeeded` or `failed`. Retry policy and task-level terminal status remain P2.4 work.

Claims carry a worker ID, expiry timestamp, and monotonically increasing lease generation. Claim, renewal, checkpoint, and completion writes verify the current unexpired generation in an immediate SQLite transaction. Reclaiming an expired running attempt keeps the attempt ID, increments its generation, and fences writes from the former worker.

Checkpoint JSON and its revision live on the attempt row, not in the event log. Checkpoint writes use expected-revision checks, enforce a bounded payload size, and reject values detected by the existing probable-secret heuristic; runtime integrations must persist credential references rather than secret values. The heuristic is defense in depth, not a complete secret detector, and this local SQLite slice does not add checkpoint encryption. Events record the checkpoint revision, attempt identity, task correlation ID, operation causation ID, and event ID; they do not copy checkpoint content.

Every persisted execution operation has an operation ID and a request fingerprint. Its state mutation, receipt, and event commit atomically. A repeated operation resolves through its receipt without another event; for state-dependent claims, a replay conflicts if that lease was superseded or expired rather than returning stale ownership. Reuse with a different request conflicts. This protects persisted state from duplicate delivery but does not promise exactly-once external tool side effects.

## Alternatives considered

1. **Store a single execution status on `Task`.** Rejected: it loses attempt history, worker ownership, and resumable state across retries.
2. **Use leases without a fencing generation.** Rejected: a worker whose lease expired could still write after another worker reclaimed the attempt.
3. **Put full checkpoint contents in events.** Rejected: checkpoints can be large or contain runtime context; the event log should keep only revision/provenance metadata.
4. **Add retry, cancellation, and approval policy now.** Deferred to P2.4 so a lease/checkpoint primitive can be tested independently from orchestration policy.

## Scope and consequences

- Local SQLite is the first persistence adapter; the future Postgres service can implement the same domain operations.
- This slice does not run a provider/runtime or make tool effects exactly once.
- The Rust snapshot API exposes attempt history and attempt-scoped event projections. It omits checkpoint contents; checkpoints remain internal recovery data.
- A completed attempt does not by itself finalize the task. P2.4 owns task-level retry and terminal-status policy.

## Acceptance criteria

- Schema v3 databases migrate to v4 without losing tasks, receipts, or events.
- Queue, claim, reclaim, renew, checkpoint, and finish operations persist their state and event metadata atomically.
- A lease generation prevents an expired/reclaimed worker from saving checkpoints or finishing an attempt.
- Checkpoints and operation receipts survive reopening the database.
- Identical operation replays do not append another event; conflicting operation-ID reuse is rejected.
- Task history and attempt detail snapshots expose status, lease/checkpoint revision metadata, and correlated events without serializing checkpoint JSON to clients.
