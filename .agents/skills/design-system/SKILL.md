---
name: design-system
description: Structure, layers, tokens, polar Crew shapes, scrolling primitives, and conventions of the standalone NomiBot design system (GPUI desktop and CMP mobile).
---

# NomiBot Design System

NomiBot is a standalone local-first multi-agent workspace with its own native **GPUI** desktop design system and **Compose Multiplatform** mobile remote UI.

## Desktop Layer Architecture (`rust/crates/nomibot-desktop/src/ds/`)

Imports flow strictly one way:
```
tokens.rs -> shapes.rs -> primitives/ -> blocks/ -> shells/ -> views/
```

- **`tokens.rs`**: Exact OKLCH Dark & Light `NomiTokens`, spacing/radius constants (`R_XS`..`R_PILL`), typography constants (`TEXT_META`, `TEXT_CONTROL`, `TEXT_BODY`, `TEXT_TITLE`, `TEXT_KPI`), `CrewId` mapping, `apply_nomi_theme(...)`, and human-readable label formatters.
- **`shapes.rs`**: 15 polar shapes (`AgentShapeName`), 8 gradient tones (`AgentTone`), 5 motions (`AgentMotion`), `CREW_LOOKS`, `polar_points()`, `cached_polar_points()` (`OnceLock` cache), and `resolve_agent_look(id, seed)`.
- **`primitives/`**: Generic reusable atoms with no domain logic (`button.rs`, `badge.rs`, `card.rs`, `choice_chips.rs`, `segmented.rs`, `skeleton.rs`, `toast.rs`, `dialog.rs`). `nv_card` always sets `.flex_shrink_0()`.
- **`blocks/`**: Rich NomiBot composites (`mascot.rs`, `chat_turn.rs`, `thinking_timeline.rs`, `artifact_card.rs`, `code_diff_card.rs`, `build_console.rs`, `approval_card.rs`, `crew_action_card.rs`, `selection_card.rs`, `clarify_card.rs`, `data_view_card.rs`, `progress_block.rs`, `media_block.rs`, `file_chip.rs`, `prompt_composer.rs`, `crew_row.rs`, `plan_card.rs`, `run_state_card.rs`, `state_banner.rs`, `inbox_row.rs`, `setting_row.rs`, `starter_chips.rs`).
- **`shells/`**: App chrome (`app_shell.rs`, `top_bar.rs`, `command_palette.rs`, `scroll_area.rs`).
  - `nv_app_shell`: 54px Spine + collapsible 256px Rail + rounded Stage + optional 310px right-side drawer (Console or Inspector, mutually exclusive).
  - `nv_top_bar`: gives `leading` `.flex_1().min_w_0()` so titles never collapse.
  - `nv_scroll_y` / `nv_scroll_y_stretch`: non-squishing `Display::Block` scroll wrappers paired with `ScrollHandle` and vertical scrollbar.
- **`views/`**: Application screens (`welcome.rs`, `home.rs`, `new_crew.rs`, `showcase_session.rs`, `chat.rs`, `scout.rs`, `workflows.rs`, `plugins.rs`, `host.rs`, `inspector.rs`, `console_panel.rs`, `overlays.rs`, `chrome.rs`, `ds_gallery.rs`).

## Living References Inside the App

- **Design System Gallery (`views/ds_gallery.rs`)**: 5-tab interactive showcase (`Overview`, `Chat`, `CodeDiff`, `Actions`, `Media`) displaying tokens, all 12 crew mascots, the 15×8 shape/tone matrix, primitives, and system states.
- **All Components Session (`views/showcase_session.rs`)**: Crew room, in developer builds only, demonstrating every chat bubble and block in one paginated, virtualized multi-turn thread.

## Conventions & Guardrails

- Reuse existing primitives and blocks before creating new ones.
- Use `NomiTokens` for all surface, border, text, and status colors (no raw hex inside components or views).
- Virtualize dynamic/long lists (`chat.rs`, `showcase_session.rs`) with `gpui::list(ListState)` and keep pagination bounded (`CHAT_PAGE_SIZE`, `SHOWCASE_PAGE_SIZE`).
- Keep `mobile/` aligned with the same Crew terminology, plain human copy, calm surface hierarchy, and Dark & Light parity.
- Keep `rust/` and `mobile/` completely standalone.
