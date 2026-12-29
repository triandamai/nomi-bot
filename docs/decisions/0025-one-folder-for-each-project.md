# ADR 0025: One folder for each project

## Status

Accepted and implemented.

## Context

A project was only a name and a description. Every crew member worked in their own folder, so one could not open a file another had written, and nobody could work on files a person already had.

## Decision

- A new command, `StartProject`, creates a project with an optional type and one folder. `CreateProject` still works as before, so older clients are unaffected.
- The folder is new and named after the project, one that is already on the computer, or a copy of a Git repository.
- A repository is copied with the person's own Git and its saved sign-ins, which Nomi never sees. Only `https` and `ssh` addresses without a password are accepted, submodules are not copied, and a copy that fails or takes over 10 minutes is removed. Nothing is ever sent back. The type and folder are in their own table (schema v14).
- A project with a type starts with a suitable crew: an engineer, a QA engineer, and a reviewer for code, or the Studio crew for creative work. Its description becomes the project context, so the crew knows what it is for.
- In the desktop app, a New project page replaces the dialog that asked only for a name. New folders go in `~/Nomi` unless another place is chosen. A first project also creates an organization.
- Project tasks run in the project's folder. Chats still use the crew member's own folder. Projects without a folder keep using each member's own.
- A missing folder stops the task with a plain reason. It is never made again, because the files may be on a drive that is not connected.
- Nomi refuses the whole disk, the home folder, hidden folders inside it, its own data, and a folder that overlaps another project's.
- A paired device can ask for a new project, but only someone at the computer can choose where its files live or copy a repository.
- Removing an organization never deletes project files.
- A confined agent's file tools now follow links and refuse any that lead outside the folder. A rules file that links outside is not read.

## Consequences

- Two crew members can work in one folder at the same time and may change the same file. Plans avoid this by making one step wait for another.
- Choosing a folder means trusting it: an `AGENTS.md` or skill inside it is given to the crew.
- The limits on links cover Nomi's file tools. Shell commands, which need approval for confined agents, and command-line agents such as Claude Code follow their own limits.
- "Always allow" for a tool also applies in the project folder.
- A project's folder cannot be changed. One made before folders existed can be given a folder once (`SetProjectFolder`), with the same checks, and not while its crew is working. Files made earlier are not moved.

## Alternatives considered

- **Copy files between crew folders:** rejected because copies drift apart.
- **Move older projects to a shared folder:** rejected because work in progress would lose its files.
