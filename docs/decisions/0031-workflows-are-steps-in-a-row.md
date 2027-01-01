# ADR 0031: A workflow is a list of steps

## Status

Accepted. Implemented in the engine and the desktop app, without schedules.

## Context

The engine could run a graph of nodes, but the app could only add a sample and never run it. A run also blocked its caller until the last step was done, could not be stopped, and was saved only at the end. The owner's design shows a workflow as a short list of steps, each done by one crew member.

## Decision

- The editor writes steps in a row, with an optional question before the last one. The engine keeps its graph format. A graph the editor cannot show without losing a part can be run, but not edited.
- A run is saved when it starts and at every step, so the page can show progress. `StopWorkflowRun` ends it and also stops the step being done.
- A workflow has one run at a time. A run that waits for a person counts as running.
- A run that was going when the app closed is marked as interrupted. It is not started again by itself, because a step may already have had an effect.
- A step that needs permission, asks a question, or hands work over fails with a plain reason. Before, it was counted as done. The same is now true for routines.
- Script nodes stay out of the editor, because they run commands without the crew's permission checks.

## Consequences

- Starting a workflow on a schedule or when something happens is not possible yet, so the editor does not offer it. Turning a workflow on and off comes with that.
- Stopping a workflow also stops another chat the same crew member is answering at that moment, because a stop applies to the crew member.
- The answers of each step are also saved in the main chat of the crew member.
- A question from a workflow is shown on the Workflows page only, not yet on Home.
