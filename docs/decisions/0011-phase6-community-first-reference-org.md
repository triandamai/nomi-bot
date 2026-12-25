# ADR 0011: Make Phase 6 community-first, not an internal-only Nomi organization

- **Status:** Accepted for roadmap scope; licensing decision remains open.
- **Decision owners:** Nomi product maintainers.

## Context

The previous Phase 6 plan centered on an internal Nomi organization and internal “Build Nomi” / “Market Nomi” projects. NomiBot is a standalone product intended for many independent users and organizations, so this plan could imply that workforce features are privileged or only useful for one internal deployment.

## Decision

- Phase 6 will make the complete organization, project, crew, workflow, approval, and artifact feature set usable by every user-created organization.
- The demo will use an opt-in, reproducible reference organization and sample projects. It will not require a special Nomi-owned organization, shared credentials, private data, or privileged internal behavior.
- Templates and seeded examples must be removable and must not inherit credentials, personal memory, or permissions.
- Maintainer workflows may still use the product to build NomiBot, but they are examples of general product use rather than a separate product mode.

## Alternatives considered

1. **Keep Phase 6 focused on an internal Nomi org.** Rejected as the primary milestone because it does not demonstrate that ordinary users can create and operate their own organizations.
2. **Remove the end-to-end demonstration.** Rejected: a multi-team example is still valuable if it is generic, reproducible, optional, and runs with user-owned accounts.
3. **Change the repository license as part of this roadmap edit.** Deferred: relicensing has contributor, copyright, and compatibility implications and requires a separate maintainer decision.

## Licensing note

The repository currently declares **PolyForm Noncommercial License 1.0.0**, which is not an OSI-approved open-source license and is not a blanket grant for commercial use. This ADR changes the product roadmap, not the license. Do not describe the current code as unrestricted “free for everyone” open source or promise commercial use until maintainers resolve licensing and provenance separately.
