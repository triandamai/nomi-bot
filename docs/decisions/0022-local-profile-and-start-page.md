# ADR 0022: Local profile and an honest start page

## Status

Accepted and implemented in the desktop app.

## Context

The app opened with an email and Google sign-in that contacted no one: the code was made and shown on the same computer, and the Google button created a session without Google. After it came a demo conversation, made-up Studio projects, and a made-up test result in the console. People could not tell what was real.

## Decision

- NomiBot has no account in local mode. The first screen asks for a name and keeps it on this computer. "Change name" replaces "Sign out", because there was nothing to sign out of.
- The name uses the storage key of the old session. An old session keeps its name, and its email address is erased the first time the app starts.
- Home is the start page. It lists what waits for a person, what needs attention, what is running, and what finished, from every organization. Approvals asked for in a chat are listed too.
- Demo screens appear only in developer builds, through search. Status words come from the engine's real state.
- Shortcuts are application-wide actions, so they work wherever the focus is. Escape closes one layer at a time.
- Notices clear themselves: confirmations after 4 seconds, warnings after 10.
- A test holds all three text colors to a contrast of 4.5:1 on every surface in both themes.

## Consequences

- A name proves nothing about who someone is. Paired devices keep their own tokens. Shared hosting (ADR 0002) will need real sign-in and must not reuse this profile as proof of identity.
- Studio chats in the side bar are still not saved across restarts. The planned navigation change merges them with Studio in Organization.

## Alternatives considered

- **Keep the sign-in screens until a server exists:** rejected because they claim a check that does not happen.
- **No name at all:** rejected because the app shows whose workspace it is, and the crew may use the name later.
