# ADR 0027: Running a code project

## Status

Accepted.

## Context

A person who asked for a game or an app had no way to try it without a terminal.

## Decision

- Nomi reads the project folder and offers one way to start it: a `dev` or `start` script in `package.json`, `cargo run`, `go run .`, Django's `manage.py`, or `main.py`. A folder with only `index.html` opens in the browser.
- The page shows the command, and the script behind it, before anything starts. Only a person's press on Run starts it. If the command changed since it was shown, Nomi refuses and shows the new one.
- Running is an engine method, not a command, so agents, automations, and paired devices cannot reach it.
- The program runs with the person's own access. Nomi removes environment settings whose names look like keys or passwords, and hides known key formats in the console.
- The console keeps the newest 500 lines in memory. It is not saved.
- Stop ends the program and everything it started: politely first, by force after 3 seconds. Closing Nomi ends all runs.
- Only an address on this computer (`localhost`) is offered as "Open in browser".

## Consequences

- Running is not isolated. The crew's code, and the packages it installs, can do anything the person can. The page says so.
- A crash of Nomi can leave a program running.
- Programs that ask questions in the terminal do not work, because nothing can be typed.
- Tools installed only through a shell setup file, such as `nvm`, may not be found when Nomi is opened from the desktop.
- A running website shows inside Nomi on macOS (ADR 0028). Elsewhere it opens in the person's browser.
