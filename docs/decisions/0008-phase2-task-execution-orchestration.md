# ADR 0008: Phase 2 task execution orchestration

- **Status:** Accepted for the local task-runner slice.
- **Decision owners:** Nomi product maintainers.

## Context

P2.2 provides durable, fenced execution attempts and checkpoints. P2.3 adds a persisted task hierarchy and schedules ready child tasks, but workers do not yet translate runtime outcomes into task state. P2.4 must connect those foundations without moving orchestration into clients or weakening the existing tool-permission boundary.

## Decision

Rust remains responsible for claiming and fencing attempts, mapping runtime outcomes to durable task state, scheduling retries and child work, and resolving task-level cancellation and approval state. Runtime adapters continue to implement `AgentRuntime`; their outputs are treated as untrusted requests for state transitions, not as authorization.

Retry is represented by a new attempt, not by erasing the failed attempt. Only retryable runtime failures create another attempt. The local default is at most three attempts with exponential delays of 1, then 2 seconds, capped at 60 seconds. The final or non-retryable failure marks the task failed. A queued retry stores its due time in SQLite and cannot be claimed early.

Cancellation is a task command. In one SQLite transaction it cancels active attempts and fences running workers; the winning transaction determines whether a racing completion is accepted. Cancelling a parent also cancels its unfinished descendants so delegated work cannot continue after its owner is stopped.

Runtime handoff creates a normal child task assigned to the requested project agent. Ready children enter the existing durable queue. The parent attempt waits without a lease while children run, then becomes claimable again after all children succeed so its supervisor can continue. Child failure propagates to the waiting parent and cancels unfinished siblings rather than being reported as success.

An approval request produced during task execution is linked to the attempt and uses the existing approval decision flow. Pending approval releases the lease and blocks the attempt. Acceptance makes that same attempt claimable again; the accepted one-time tool grant is scoped to the task, agent, tool, and arguments and is consumed by the runtime before execution. Decline fails the task without retry. Existing `AgentRuntime` permission checks remain authoritative for all other calls.

On restart, queued attempts and due retries remain claimable. Expired running attempts are reclaimed with a higher lease generation and the existing checkpoint; stale workers remain fenced. This is recoverable at-least-once execution, not exactly-once external side effects.

## Alternatives considered

1. **Let the UI interpret runtime outcomes and schedule retries or child tasks.** Rejected: clients would become competing orchestration authorities and could diverge after reconnects.
2. **Overwrite or reset failed attempts for retries.** Rejected: it destroys attempt history and weakens event provenance.
3. **Retry every error indefinitely.** Rejected: permanent failures could create an unbounded loop. Retries are bounded and only used for retryable failures.
4. **Treat approval as an ordinary retry.** Rejected: re-running without a durable, single-use approval grant could either bypass consent or repeatedly block on the same action.
5. **Complete a supervisor task as soon as it hands off.** Rejected: the parent would appear complete before delegated work finishes or the supervisor resumes.

## Scope and consequences

- SQLite remains the first persistence adapter. The migration must preserve existing task attempts, checkpoints, receipts, event history, and lease generations.
- Attempt snapshots may show queued, running, awaiting-approval, awaiting-children, succeeded, failed, and cancelled states; checkpoint and approval-grant contents remain private.
- Restart recovery may repeat an external action if the process stopped after the action but before its durable result. Capabilities requiring stronger guarantees must provide their own idempotency.
- The retry limits and delays are a local default. A future organization permission/retry policy may override them through Rust-owned configuration; clients do not supply policy per retry.

## Acceptance criteria

- Failed attempts are retained; retryable failures queue a bounded attempt with deterministic backoff, and terminal failures update task status.
- Cancellation atomically fences active work, including delegated descendants, and a stale completion cannot overwrite cancellation.
- Handoff creates and schedules a project-scoped child; the parent resumes only after successful child completion.
- Approval pauses an attempt durably, acceptance resumes it with a single-use scoped grant, and decline fails it without retry.
- Reopening storage preserves queued, waiting, and checkpointed state; expired leases can be reclaimed with fencing.
- Deterministic fake-runtime tests cover outcome mapping, retry timing, handoff, approval, cancellation races, and restart recovery.

The host invokes `run_next_execution` repeatedly according to its own worker lifecycle and concurrency policy. This slice deliberately does not start an unbounded background worker from engine construction.
