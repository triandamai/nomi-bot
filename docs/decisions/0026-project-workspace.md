# ADR 0026: One workspace for an open project

## Status

Accepted. ADR 0029 replaces waiting for Start and approving files in the chat.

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

## Update: the page follows the design

The first version of the page passed its tests but was not readable: a long request shrank to a strip one letter wide. The tests only checked that the page draws.

- The page is two panels on the window's background, not one frame. The chat is 320 to 640 pixels wide, and the result keeps at least 520. Drag the bar, or focus it and press the arrow keys.
- Approval is asked in the chat only. "Ask for changes" is written there too; sending it asks for a new version and declines the old one, which is kept.
- A finished file is announced in the chat and shown on the right, so its text is not repeated. Other long answers are shortened, with "Show all".
- "Undo changes" goes back to the plan as Nomi first wrote it. "Change the plan" and "Do this again" copy a plan into a new draft, so the old one stays as a record.
- A role is shown next to a name only when it is known.
- "Stop this work" after a failure and "Continue without pictures" are in the design but not in the engine, so they are left out.
