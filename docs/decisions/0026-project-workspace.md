# ADR 0026: One workspace for an open project

## Status

Accepted.

## Context

Opening a project led to separate Work and Studio tabs. A person had to know which one to use, could not see the conversation beside the result, and could not change a plan or go on after a problem.

## Decision

- An open project has its chat on the left and its result on the right, with a bar to resize them.
- The chat is not a second store. It is drawn from the project's plans, steps, answers, and decisions, so it is right after a restart.
- A request makes a plan that waits (`ProposeWork`). A person can remove or add steps (`UpdateTaskPlan`), then presses Start. A plan that has started can no longer be changed.
- `ResumeTaskPlan` goes on after a failure or a stop. Finished steps keep their answers and are not run again.
- Code projects get build, test, and check steps when those crew members exist. The first request of a creative project makes a file of the project's type. `@name` asks one crew member.
- Preview opens the newest result by itself, once for each version, so another choice is respected.
- Files are read through the engine. It leaves out links, hidden files, and downloaded packages, reads at most 200,000 bytes of a file, and refuses paired devices.

## Consequences

- The chat shows the 20 newest requests. Older ones are in Projects, under Work.
- The viewer is read-only. Changes go through the crew or the person's own editor.
- Slides are read back from the stored deck and drawn by the app. Its HTML is never run, and other HTML files still show as source text.
- Video and sound play inside the project on macOS (ADR 0028), and otherwise in the person's own player, from one copy inside Nomi's data that the next one replaces. This works before approval, because a reviewer must see the file. "Save a copy" still waits for approval.
