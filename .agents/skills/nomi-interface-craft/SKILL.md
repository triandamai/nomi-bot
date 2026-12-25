---
name: nomi-interface-craft
description: Interaction craft rules for NomiBot multi-step flows, welcome, chat composer, approvals, drawers, and keyboard-first desktop UX.
---

# NomiBot Interface Craft

Apply this skill when designing or refining interactive flows in NomiBot (welcome, crew chat, approvals, plans, command palette, right-side Console & Inspector drawers).

## Rules

1. **Instant, honest feedback:** Every click (approve, decline, toggle, send, clear, copy) updates state immediately and surfaces plain human feedback via badge state or toast — never silent no-ops or raw backend codes.
2. **Keyboard-first desktop ergonomics:** Focus the primary input on entry (name input on the welcome screen, search input when opening the Command Palette), handle `Enter` submission cleanly, and let `Escape` close the top layer.
3. **Calm multi-step flows:** Keep welcome, onboarding, and approval steps focused on one decision per card without repeating context or piling secondary actions next to the primary CTA.
4. **Pagination & virtualization by default:** Load bounded pages (`CHAT_PAGE_SIZE`, `SHOWCASE_PAGE_SIZE`), render threads through `gpui::list(ListState)`, and reveal newly sent messages smoothly without rebuilding off-screen markdown or mascots.
5. **Mutual exclusion & safe defaults:** Secondary drawers (Console, Inspector) start hidden and swap cleanly inside the single right-side panel slot so the Stage keeps generous reading width.
6. **Purposeful motion only:** Avoid decorative motion that competes with reading or hurts frame time. When adding transitions, verify they remain interruptible and fast using `better-motion`.
