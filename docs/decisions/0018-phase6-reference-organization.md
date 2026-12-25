# ADR 0018: Optional reference organization

## Status

Accepted and implemented in local mode.

## Context

ADR 0011 requires an example that anyone can use, with no private path.

## Decision

- `InstallReferenceOrganization` creates four departments, thirteen template agents, and two projects: Build a product and Launch a product. It uses the same storage and plan functions as any other organization. Its templates carry a catalog version, `reference@1`.
- Every plan waits for a person to start it. No credentials, memory, or elevated permissions are seeded.
- If installation fails part-way, what was created is removed.
- `DeleteOrganization` removes any organization with its projects, plans, and files. It can also remove template agents that nothing else uses; agents a person created are always kept.

## Consequences

- Anyone can look around, run the demo with their own accounts, and remove it without a trace in their other work.
- Deletion cannot be undone. Clients must confirm it.

## Alternatives considered

- **Ship a seeded database:** rejected because it would bypass validation and be hard to remove.
