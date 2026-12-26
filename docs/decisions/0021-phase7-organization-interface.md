# ADR 0021: Organization page in the desktop app

## Status

Accepted and implemented in local mode. ADR 0024 replaces the page layout; the commands and snapshots still apply.

## Context

The product needs one place to manage work and crew. Nomi v2 has web journeys for these areas, but NomiBot desktop is the client that runs the engine.

## Decision

- The desktop app is the canonical shell for local mode. One Organization page holds the new areas and keeps the existing pages:

  | Product area | Where | Contract |
  | --- | --- | --- |
  | Overview | Organization → Overview | `OrganizationOverview` |
  | Projects | Organization → Projects | `OrganizationOverview`, `PlanDetail`, `AssignWork`, `StartTaskPlan` |
  | Teams, Agents | Organization → Crew, and the existing Crew rail | `OrganizationOverview`, `AgentList` |
  | Studio | Organization → Studio | `StudioStatus`, `InstallStudioCrew`, `StartStudioProduction` |
  | Automations | Organization → Automations; Scout and Workflows stay in Workspace | `ProjectAutomations` and the automation commands |
  | Discover | Organization → Discover | `CrewCatalog`, `CrewPackageFile`, and the crew commands |
  | Settings | Settings | existing commands |

- The page keeps only the current selection. Every rule and state change stays in Rust commands and snapshots.
- A plain request becomes a plan in the engine: a mentioned agent first, then a Studio production when the words name a deliverable, then the project's main agent. The rules are deterministic; no model decides who gets work.
- Removal, installation, and repeated runs always need an explicit action. Repeats made from the page ask before every run.

## Consequences

- Mobile can reuse the same commands and snapshots, but has no screens for them yet.
- Some options exist only as commands: daily times, event triggers, limits, media account settings, departments, and packaging plans with a crew.

## Alternatives considered

- **Rebuild the Nomi v2 web app here:** rejected as a second product surface.
- **One page per area in the side bar:** rejected because it would crowd the navigation.
