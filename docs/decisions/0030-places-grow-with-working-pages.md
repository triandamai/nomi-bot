# ADR 0030: Places are added when their page works

## Status

Accepted. Changes the list of places in ADR 0024.

## Context

The owner's design has nine places: Home, Threads, Studio, Library, Workflows, Crew, Discover, Usage, and Settings. The app had five. Adding all nine at once would lead people to empty pages.

## Decision

- A place joins the side menu only when its page works. The order follows the design.
- Threads is the first. It lists chats with every crew member, crew rooms, and projects, the latest first. A chat or room opens beside the list. A project opens on its own page, because its chat and result belong together.
- Projects is now called Studio. The tab that was called Studio is "Make files", and its crew is "the creative crew".
- A new thread is with the lead of the crew. It is named after its first message, and an empty one is used again. It becomes a project only when someone starts one from Home or New project.
- Existing shortcuts keep their pages: Command or Control with 1 to 4. Threads is 5 until the menu is complete, so nobody learns new numbers more than once.

## Consequences

- Library, Workflows, and Usage are still to come. Workflows stays in Settings until then.
- The list has the latest 100 chats. Older ones are with their crew member on the Crew page.
- In the code, commands and data keep the name project. Only the words people read changed.
