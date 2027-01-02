# ADR 0032: A schedule is part of the workflow

## Status

Accepted. Implemented in the engine and the desktop app.

## Context

Workflows could only be started by hand. The owner's design starts them "Every Monday at 08:00". Automations already have schedules, but they start task plans, count in UTC, and know no weekdays. Routines have intervals without a fixed time.

## Decision

- The schedule is an optional field of the workflow graph. Steps and schedule are saved together, and older workflows read as having none.
- It is every day, a day of the week, or the first day of the month, at a time on the clock of this computer. When clocks go forward and that time does not exist, it runs one hour later the same day.
- The next time is kept in its own table and worked out again when the workflow is saved or taken.
- A turn is taken before the run starts, so two running apps never both start it. However many turns were missed while the app was closed, it runs once.
- Due workflows run side by side. One that is still running or waits for a person skips its turn.
- Turning a schedule off keeps it. The workflow can still be run by hand.
- Home lists every workflow that waits for a person, and every scheduled one whose last run failed.

## Consequences

- Nothing runs while the app is closed. The editor says so.
- After a change of time zone, the next run still happens at the time worked out before. The one after that follows the new zone.
- Permissions are the same as for a run by hand. A step that needs permission fails with a reason, and is not approved because a schedule started it.
- "Something happens" from the design is not offered. Folders, repositories, and mail are not watched yet.
