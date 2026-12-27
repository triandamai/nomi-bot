# ADR 0029: One request starts the work

## Status

Accepted. Replaces the "waits for Start" and "approve in the chat" parts of ADR 0026.

## Context

Starting a project took a form with a type, a description, a name, and a folder. Then the person sent the same words again, pressed Start, and approved every finished file. That is too much before and after the actual work.

## Decision

- New project is one message box. Sending it makes the project, opens it with the chat beside the result, and starts the crew (`begin_project` in the engine).
- Home has the same box, ready for typing when the app opens. A plain question goes to the crew through a link under it.
- The type comes from the request's own words. When they do not say, Scout picks one from the fixed list, within 15 seconds. Without an answer it is a document, which needs no extra account. A person can still choose the type, name, and folder under the box.
- Every message in a project starts at once (`AssignWork`). A plan waits for Start only when the person chose "Change the plan".
- In a creative project, a message about the finished file makes its next version. Naming another kind of file makes a new one.
- Requests in one folder take turns, oldest first, so two pieces of work never change the same files at once. Other projects do not wait.
- A finished file is not a question. "Save a copy" is the person's approval, recorded as before. The engine still refuses to export a version nobody approved.
- Claude Code, Codex, and Gemini may save files in the project's folder without asking (`acceptEdits`, `workspace-write`, `auto_edit`). Nobody can answer their question in the background, so before this they could not save anything. A crew member set to "Ask before acting" is not given this.

## What is still asked

- Terminal commands and other tools marked destructive, for crew members on Nomi's own runtime.
- Each run of an automation that was set to ask.

No setting that turns off all checks of a CLI tool is ever used.

## Consequences

- Work, and its cost, starts with one press. Stop is always in the chat.
- A failed or waiting request holds back later ones only while it is still in progress.
- Claude Code and Gemini may still refuse terminal commands, so their "Test it" step can be limited to reading. Codex runs them inside its own sandbox.
- When work cannot start, for example without an account for video, the project opens with the reason and the request stays in the box.
