# NomiBot — Agent Instructions

NomiBot is a standalone, local-first multi-agent workspace with:
- **`rust/`**: Command-driven Rust engine, SQLite storage, LLM/plugin/MCP/skill/Scout crates, host gateway, headless daemon, and native **GPUI** desktop app (`rust/crates/nomibot-desktop`).
- **`mobile/rust/`**: Standalone remote client SDK workspace (`nomibot-remote-client`, `nomibot-remote-ffi`).
- **`mobile/`**: Compose Multiplatform (Android & iOS) remote-control companion app.

This repository is strictly standalone under the **PolyForm Noncommercial License 1.0.0** (`LICENSE`). Code owner: `@triandamai` (`.github/CODEOWNERS`).

## Mandatory: Read `.agents/` First

Before planning, editing, or reviewing code, **always** read and follow:
1. `.agents/rules/always-sync-latest-code.md` — always fetch `origin/main`, check PR state, and branch from fresh `origin/main` before working.
2. `.agents/rules/strict-tdd-no-test-bypass.md` — strict Red → Green → Refactor TDD, never delete/skip/weaken failing tests.
3. `.agents/rules/nomi-design-taste.md` — NomiBot visual taste, Crew identity, surface cleanliness, and scroll/layout invariants.
4. The relevant skill(s) under `.agents/skills/<name>/SKILL.md`:

| Skill | When to use |
| --- | --- |
| `design-system` | Changing or adding anything in `rust/crates/nomibot-desktop/src/ds/` or `src/views/` |
| `design-audit` | Full cross-discipline UI, layout, token, scroll, state, and copy audit |
| `better-ui` | Concentric border radii, optical alignment, surface elevation, icons |
| `better-colors` | OKLCH palettes, semantic color roles, contrast measurement |
| `better-design-system` | Layer boundaries, closed props, reuse, naming, token hygiene |
| `better-interface` | Orchestrated multi-domain interface review and ranked findings |
| `state-machine` | Enumerating and working through every state of a single component |
| `nomi-design-taste` | Visual polish, Crew identity, calm non-duplicated chrome |
| `nomi-interface-craft` | Multi-step flows (welcome, approvals, plans, drawers, composer) |
| `better-layout` | Grouping, alignment, spacing, resize and scroll structure |
| `better-typography` | Type scale, line height, wrapping, truncation, tabular numerals |
| `better-accessibility` | Keyboard navigation, focus states, hit targets, contrast floors |
| `better-motion` | Transitions and purposeful animation performance |
| `better-writing` | Plain human copy, labels, empty states, error messages |
| `interface-review` | Change-scoped UI review for diffs, branches, and PRs |
| `build-design` | Implementing UI from mockups or design references |
| `setup-design-system` | Documenting or updating design-system conventions |
| `viewport-audit` | Checking narrow/wide resize and clipping behavior |
| `explain-interface` | Explaining how a screen or UI component is structured |
| `variant` / `break` / `afk` / `upskill` | Exploring alternatives, stress-testing states, and UI workflows |

## Engineering & UI Rules

- **GPUI pins & compatibility:** Keep `gpui = "0.2.2"` (`runtime_shaders`), `gpui-component = "0.5.1"`, and `gpui-component-assets = "0.5.1"`.
- **Layout & scrolling:** Never use bare `overflow_y_scrollbar()` on tall flex columns; use `nv_scroll_y` / `nv_scroll_y_stretch` (`src/ds/shells/scroll_area.rs`) or `gpui::list(ListState)` for virtualized threads. Always keep `.flex_shrink_0()` on cards/turns and `.flex_1().min_w_0()` on `nv_top_bar` leading titles.
- **Right-side drawers:** Keep Console and Inspector hidden by default and mutually exclusive inside the single right-side panel slot.
- **Mascot perf:** Use `cached_polar_points()` with viewport culling in `src/ds/blocks/mascot.rs`.
- **No AI attribution:** Write Conventional Commits and PRs as a human author. Never credit an AI tool or model in commits, PRs, comments, or docs.
- **Plain human copy:** Never expose raw `{:?}` enum dumps, internal error codes, or stack traces in UI text.
- **Verification honesty:** Never claim a test, clippy check, build, or visual check passed unless run after the final edit; mark unseen live pixels as unverified.
- **Keep logic decoupled for deterministic unit tests:** Test desktop state via `DesktopAppState::boot_for_test` / `DesktopAppState::boot_for_test_at`, mobile Rust SDK/FFI against `wiremock::MockServer` and in-memory secret stores, and mobile Kotlin controllers/serialization in `commonTest` via `RemoteClientGateway` and injectable coroutine dispatchers.

## Verification Commands

```bash
# Rust desktop & engine
cd rust
cargo test -p nomibot-desktop
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Mobile remote SDK & FFI (Rust)
cd mobile/rust
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Mobile Kotlin Multiplatform (AGP 9: do NOT use `./gradlew test`, which skips KMP library host tests)
cd mobile
./gradlew :shared:sdk:testAndroidHostTest :shared:app:testAndroidHostTest \
  :koverXmlReport :koverLog
```

### Coverage Reports

```bash
# Desktop & Engine Rust coverage
cd rust
cargo llvm-cov --workspace --lcov --output-path coverage/rust-desktop.lcov
cargo llvm-cov report --json --summary-only --output-path coverage/rust-desktop-summary.json

# Mobile Rust SDK & FFI coverage
cd mobile/rust
cargo llvm-cov --workspace --lcov --output-path coverage/mobile-rust.lcov
cargo llvm-cov report --json --summary-only --output-path coverage/mobile-rust-summary.json

# Combined Markdown summary (after running KMP `:koverXmlReport` above)
python3 .github/scripts/summarize_coverage.py \
  --rust-desktop rust/coverage/rust-desktop-summary.json \
  --mobile-rust mobile/rust/coverage/mobile-rust-summary.json \
  --mobile-kotlin mobile/build/reports/kover/report.xml
```

## CI, Pull Requests & Releases

- Work on a dedicated feature branch cut from fresh `origin/main`; never push directly to `main` or to an already-merged PR branch. Complete `.github/pull_request_template.md` on every PR.
- **CI (`.github/workflows/ci.yml`):** Runs on every PR to `main`, merge queue (`merge_group`), merge/push to `main`, and `workflow_dispatch`. Covers Desktop & Engine Rust (Linux + macOS), Mobile Rust SDK/FFI, Mobile Kotlin KMP host tests, and the unified coverage report, gated by the required **`ci-gate`** check.
- **Releases (`.github/workflows/release.yml`):** Triggered by pushing SemVer tags (`v*`, e.g., `v0.1.0`, `v1.0.0-rc.1`) or `workflow_dispatch`. Re-runs verification suites, builds cross-platform `nomibot-desktop` and `nomibot-daemon` archives (Linux `x86_64`, macOS `arm64`/`x86_64`, Windows `x86_64`) and the Android release APK, generates `SHA256SUMS.txt`, and publishes a GitHub Release with generated notes. Only tag commits on `origin/main` whose `ci-gate` check is green.
