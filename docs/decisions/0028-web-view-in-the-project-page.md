# ADR 0028: A web view in the project page

## Status

Accepted.

## Context

A website, a game in a page, or a video could only be seen outside Nomi, so a person had to leave the project to check the result.

## Decision

- On macOS, the project page shows them in the system's own web view (WebKit), through the `webview` feature of the pinned `gpui-component`. No browser is shipped with Nomi.
- Windows and Linux keep opening the browser or player. Linux would need extra system packages, and Windows has not been tried.
- Nothing opens by itself. A person presses "Show here" or "Play".
- The view never gets the disk. Files come through a handler that serves one project folder, or one media file. It refuses hidden files, `..`, and links that lead outside.
- The view can only go to addresses on this computer. New windows and downloads are refused, and cookies and history are not kept.
- The system draws the view above Nomi's own interface, so it hides while a dialog, the search, or the model list is open.

## Consequences

- Sites that embed pages from the internet, such as a video from another site, do not show them here. "Open in browser" does.
- A shown page can still load scripts and images from the internet, as in any browser.
- Notices in the corner may be partly covered by a shown page.
- `Cargo.lock` lists packages for other systems that macOS and Linux builds do not use.
