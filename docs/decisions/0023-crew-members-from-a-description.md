# ADR 0023: Crew members made from a description

## Status

Accepted and implemented in the engine and the desktop app.

## Context

The "New crew member" dialog asked for a runtime and a job title, then gave everyone the same general instructions. NomiBot already ships thirteen specialists for organizations, such as an engineer and a visual designer, but a person making their own crew member could not start from one.

## Decision

- `CreateCrewMember` takes a name, a description, a look, an optional model, and a base: `scout` (the default) or `general`.
- With `scout`, the engine sends the description to Scout, on Scout's own model, and asks for one specialist. The answer counts only if it names exactly one specialist in the catalog. Nothing else in the answer is used.
- Scout has 30 seconds. If it fails, is late, or answers unclearly, the engine matches words in the description. If nothing matches, or there is no description, the crew member starts as a general helper. Creating never fails because Scout is unavailable.
- With `general`, Scout is not asked.
- The specialist's instructions come first and the description follows, marked as the one to obey when they differ.
- A new crew member always gets confined permissions. Neither the description nor Scout can grant more. The model is the main crew member's unless the person chooses another.
- The base is stored as `base:<specialist>`. It has no `/`, because agents whose base has one belong to an organization and are deleted with it.
- The dialog is replaced by a full page with a live preview, suggestions, and one button. Creating runs in the background.

## Consequences

- The description goes to the provider that Scout's model uses. That is the same place any message to Scout goes.
- With an API or local model, Scout gets no tools for this question. With a command-line subscription, the vendor's program runs as in any Scout chat, under its own tool rules; NomiBot does not switch its tools off.
- The choice is made once. Editing the description later does not choose again.
- A crew member's role in the side bar now names their specialist.
- The page offers no field for a job title. A connected subscription is chosen under Model.

## Alternatives considered

- **Let Scout write the instructions:** rejected because untrusted text would become instructions nobody reviewed.
- **Only match words:** rejected as the main way because descriptions rarely use the catalog's words. It remains the fallback.
- **Ask the person to pick a specialist from a list:** rejected because it asks for knowledge of the catalog. General remains as the one explicit choice.
