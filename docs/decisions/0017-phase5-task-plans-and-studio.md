# ADR 0017: Task plans and Studio production

## Status

Accepted and implemented in local mode.

## Context

Creative work needs several specialists, intermediate files, and revisions. NomiBot already had durable tasks, dependencies, and attempts, but no way to create a whole plan or to turn a step's result into a file.

## Decision

- A plan is a parent task with child steps, created in one transaction. Nothing runs until the plan starts. The parent has no agent of its own and settles when its steps do: one failed step fails the plan and cancels the rest.
- A step may declare one deliverable: its kind, capability, title, whether to request review, and what it revises. The engine saves the agent's result through a production adapter as an artifact version with lineage.
- Adapters are registered per capability. Documents and presentations are built in, images and narration use the person's own API account, and video is assembled with a local ffmpeg.
- Before any agent runs, a plan checks that every capability it needs is available and explains what to connect.
- The Studio crew is eight template agents that join a project. Agents are shared between projects of one organization and never between organizations, because agents carry memory.
- A change request becomes a one-step plan for the agent that made the file, and saves a new version. The old one stays.
- Workers renew their lease while a step runs. A restart after a file was saved finishes the step without saving it twice.

## Consequences

- Studio, plain assignments, automations, and shared crews all use the same plan and recovery rules.
- Image and audio calls remain at-least-once: a crash between the provider's answer and the save can cost a second call.

## Alternatives considered

- **A separate Studio pipeline:** rejected as a second orchestrator.
- **Let agents save files through a tool call:** rejected because the plan could not guarantee that the promised file exists.
