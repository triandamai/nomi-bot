# ADR 0024: Five places and one Studio

## Status

Accepted and implemented in the desktop app. ADR 0030 replaces the number of places and the name Projects.

## Context

The side bar had four unlabeled icons, and a crew list beside every page. There were two Studios: one in the crew list, whose list of chats was lost on restart, and one in Organization, which saves plans and files. Scout, Workflows, Plugins, and Remote Host each existed twice, as a page and as a Settings tab.

## Decision

- Every page belongs to one of five labeled places:

  | Place | Holds |
  | --- | --- |
  | Home | What to ask for, and what needs a person |
  | Projects | The former Organization page: Overview, Work, Crew, Studio, Automations |
  | Crew | Chats, crew rooms, and making a crew member |
  | Discover | Crews to add or share |
  | Settings | General, Scout & Routines, Workflows, Plugins, Remote Host |

- Shortcuts follow that order: Command or Control with 1 to 4, and with a comma for Settings.
- The crew list appears only in Crew. The number of items that need a person moves from the profile button to Crew.
- Studio exists once, in Projects. The Studio list beside the crew is removed.
- When the app starts, the engine lists the chats from the old Studio list again, under the crew member they were with, named after their first message. A crew member with more than one chat shows them under their name.
- Discover works before there is an organization. Adding a crew still needs a project.

## Consequences

- This replaces the page layout in ADR 0021. Commands and snapshots are unchanged, and there is no database migration.
- Command 2, 3, and 4 now open different pages than in ADR 0022. Crew rooms no longer have their own shortcut.
- Studio in Projects makes files, not code. Coding goes to a crew member in Crew, or to Work in a project.
- The titles of old Studio chats were never saved, so they cannot be restored.

## Alternatives considered

- **Save the old Studio list:** rejected because it would keep two features with one name.
- **Turn old Studio chats into projects:** rejected because a chat has no plan, crew, or files to move.
