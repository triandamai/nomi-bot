# ADR 0019: Automations and background work

## Status

Accepted and implemented in local mode.

## Context

Routines and workflows existed, but nothing ran them on schedule, and nothing executed queued work unless a caller asked.

## Decision

- An automation belongs to a project and holds a trigger, a plan, and limits. Triggers are manual, interval, daily (UTC), or an event in the same project.
- Each trigger has a unique key, so the same schedule slot or event can start at most one run. Missed schedule slots catch up once instead of once per slot.
- Limits cap active runs and runs per day. A run that hits a limit is saved as skipped, with the reason.
- A run can wait for approval, survives restarts while it waits, and starts its plan only after a person approves.
- An automation never reacts to plans it started itself.
- Retries, cancellation, and recovery come from the plan's own tasks, not from a second mechanism.
- `start_background_work` runs due automations, due routines, and queued steps inside the desktop app and the daemon.
- Workflow runs that stop at an approval node can now be continued or declined.

## Consequences

- Work continues without an open screen, as long as the app or daemon is running.
- Daily times are stored in UTC and do not follow daylight saving time.
- A workflow run interrupted by a crash while it resumes stays marked as running.

## Alternatives considered

- **A cron library with its own job store:** rejected because runs would live outside task state.
- **Run every missed slot after downtime:** rejected because it could start a burst of paid work.
