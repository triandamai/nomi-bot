use gpui::{div, prelude::*, px, ClipboardItem, Context, FontWeight, IntoElement, SharedString};
use gpui_component::IconName;
use nomibot_core::ApprovalStatus;

use crate::ds::blocks::{
    nv_agent_shape, nv_answer_card, nv_approval_card, nv_artifact_preview_card,
    nv_boundary_action_card, nv_build_console, nv_citations_block, nv_clarify_card,
    nv_code_snippet_card, nv_connect_action_card, nv_crew_row, nv_crew_turn, nv_data_table_card,
    nv_decision_card, nv_decision_option_box, nv_file_chip, nv_file_diff_card,
    nv_image_preview_card, nv_link_action_card, nv_mascot, nv_memory_chip,
    nv_plan_card, nv_plan_run_card, nv_project_launch_card, nv_reminder_action_card,
    nv_run_state_banner, nv_selection_card, nv_shell_output_card, nv_starter_chip, nv_state_banner,
    nv_summary_divider, nv_task_progress_card, nv_thinking_timeline, nv_todo_card, nv_user_turn,
    nv_voice_block, selection_running_total, ArtifactViewTab, BoundaryAltView, CitationItem,
    CitationKind, ConsoleLevel, ConsoleLineView, CrewRowStatus, DecisionOptionView, DiffFileStatus,
    DiffFileView, DiffLine, DiffLineKind, FileChipStatus, NvRunStateKind, NvStateKind,
    PlanRunState, PlanStepView, SelectionItemView, ThinkingStepKind, ThinkingStepView,
    TodoItemState, TodoItemView,
};
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{
    nv_badge, nv_button, nv_card, nv_choice_chip, NvBadgeTone, NvButtonSize, NvButtonVariant,
    NvCardElevation, NvCardPadding,
};
use crate::ds::shapes::{AgentShapeName, AgentTone};
use crate::ds::shells::{nv_scroll_y, nv_top_bar};
use crate::ds::tokens::{apply_nomi_theme, CrewId, NomiTokens, R_MD, R_PILL, R_XS, TEXT_KPI, TEXT_META};
use crate::state::DsGalleryTab;
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_ds_gallery(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);

        let topbar = nv_top_bar(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(nv_mascot(CrewId::Nomi, 22.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child("Nomi Design System v4"),
                )
                .child(nv_badge("GPUI Native", NvBadgeTone::Accent, true, &t))
                .into_any_element(),
            nv_button(
                "ds-theme-toggle",
                if self.state.dark_mode { "Light mode" } else { "Dark mode" },
                NvButtonVariant::Secondary,
                NvButtonSize::Sm,
                Some(if self.state.dark_mode {
                    IconName::Sun
                } else {
                    IconName::Moon
                }),
                None,
                &t,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.state.dark_mode = !this.state.dark_mode;
                apply_nomi_theme(this.state.dark_mode, Some(window), cx);
                cx.notify();
            }))
            .into_any_element(),
            true,
            &t,
        );

        let tabs = [
            (DsGalleryTab::Overview, "Overview"),
            (DsGalleryTab::Chat, "Chat & Thinking"),
            (DsGalleryTab::CodeDiff, "Code, Diff & Console"),
            (DsGalleryTab::Actions, "Actions & Forms"),
            (DsGalleryTab::Media, "Media & Voice"),
        ];
        let mut seg = nv_segmented_track(&t);
        for (tab, label) in tabs {
            seg = seg.child(
                nv_segmented_option(
                    SharedString::from(format!("ds-tab-{label}")),
                    label,
                    None,
                    self.state.ds_tab == tab,
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.ds_tab = tab;
                    cx.notify();
                })),
            );
        }

        let mut body = div()
            .w_full()
            .max_w(px(940.0))
            .flex_shrink_0()
            .px(px(32.0))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(TEXT_KPI))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child("Component Library"),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(t.text_2)
                            .child("Interactive Nomi v4 primitives, polar shapes, chat turns, diffs, console, actions, approvals, citations, attachments, and voice."),
                    ),
            )
            .child(div().flex().child(seg));

        match self.state.ds_tab {
            DsGalleryTab::Overview => {
                body = self.fill_ds_overview(body, &t);
            }
            DsGalleryTab::Chat => {
                body = self.fill_ds_chat(body, &t, cx);
            }
            DsGalleryTab::CodeDiff => {
                body = self.fill_ds_code_diff(body, &t, cx);
            }
            DsGalleryTab::Actions => {
                body = self.fill_ds_actions(body, &t, cx);
            }
            DsGalleryTab::Media => {
                body = self.fill_ds_media(body, &t, cx);
            }
        }

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(topbar)
            .child(nv_scroll_y("ds-scroll", &self.ds_scroll, body))
    }

    fn ds_section(title: &'static str, t: &NomiTokens) -> gpui::Div {
        div()
            .pt(px(6.0))
            .text_size(px(TEXT_META))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(t.text_3)
            .child(title)
    }

    fn fill_ds_overview(&self, body: gpui::Div, t: &NomiTokens) -> gpui::Div {
        let swatches = [
            ("--nv-bg", t.bg),
            ("--nv-rail", t.rail),
            ("--nv-surface", t.surface),
            ("--nv-surface-2", t.surface_2),
            ("--nv-accent", t.accent),
            ("--nv-warn", t.warn_badge_bg),
            ("--nv-danger", t.danger),
            ("--nv-info", t.info),
            ("--nv-violet", t.violet),
        ];
        let mut swatch_row = div().flex().flex_wrap().gap(px(10.0));
        for (name, color) in swatches {
            swatch_row = swatch_row.child(
                nv_card(NvCardElevation::Flat, NvCardPadding::Sm, t)
                    .w(px(116.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(36.0))
                            .rounded(px(R_MD))
                            .bg(color)
                            .border_1()
                            .border_color(t.border),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.text_2)
                            .child(name),
                    ),
            );
        }

        let mut mascot_row = div().flex().flex_wrap().gap(px(10.0));
        for crew in CrewId::ALL {
            mascot_row = mascot_row.child(
                nv_card(NvCardElevation::Flat, NvCardPadding::Sm, t)
                    .w(px(92.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .child(nv_mascot(*crew, 32.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child(crew.display_name()),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_3)
                            .child(crew.role_hint()),
                    ),
            );
        }

        let mut shapes_grid = div().flex().flex_col().gap(px(8.0));
        for shape in AgentShapeName::ALL {
            let mut row = div().flex().items_center().gap(px(12.0)).child(
                div()
                    .w(px(76.0))
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text_3)
                    .child(shape.label()),
            );
            for tone in AgentTone::ALL {
                row = row.child(nv_agent_shape(*shape, *tone, 32.0, false));
            }
            shapes_grid = shapes_grid.child(row);
        }

        body.child(Self::ds_section("OKLCH TOKENS", t))
            .child(swatch_row)
            .child(Self::ds_section("CREW MASCOTS (POLAR SHAPES + GRADIENTS + PILL EYES)", t))
            .child(mascot_row)
            .child(Self::ds_section("AGENT SHAPE MATRIX (15 POLAR SHAPES × 8 TONES)", t))
            .child(nv_card(NvCardElevation::Flat, NvCardPadding::Md, t).child(shapes_grid))
            .child(Self::ds_section("PRIMITIVES — BUTTONS, BADGES, CHIPS & SEGMENTED", t))
            .child(
                nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(nv_button("ds-b1", "Ask Nomi", NvButtonVariant::Primary, NvButtonSize::Md, None, Some(IconName::ArrowUp), t))
                            .child(nv_button("ds-b2", "Secondary", NvButtonVariant::Secondary, NvButtonSize::Md, None, None, t))
                            .child(nv_button("ds-b3", "Ghost", NvButtonVariant::Ghost, NvButtonSize::Md, None, None, t))
                            .child(nv_button("ds-b4", "Decline", NvButtonVariant::Danger, NvButtonSize::Md, None, None, t)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(nv_badge("Neutral", NvBadgeTone::Neutral, false, t))
                            .child(nv_badge("Ready", NvBadgeTone::Accent, true, t))
                            .child(nv_badge("Needs you", NvBadgeTone::Warn, true, t))
                            .child(nv_badge("Error", NvBadgeTone::Danger, true, t))
                            .child(nv_badge("Thinking", NvBadgeTone::Violet, true, t)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(nv_choice_chip("ds-c1", "All", Some(3), true, t))
                            .child(nv_choice_chip("ds-c2", "Crew", Some(1), false, t))
                            .child(nv_choice_chip("ds-c3", "Plugins", Some(1), false, t)),
                    )
                    .child(
                        div().w(px(280.0)).child(
                            nv_segmented_track(t)
                                .child(nv_segmented_option("ds-s1", "Crew", Some(IconName::Bot), true, t))
                                .child(nv_segmented_option("ds-s2", "Studio", Some(IconName::Settings2), false, t)),
                        ),
                    ),
            )
            .child(Self::ds_section("STARTER CHIPS, CREW ROW & PLAN CARD", t))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(nv_starter_chip("ds-sc1", CrewId::Koda, "Build HTTP tool", t))
                    .child(nv_starter_chip("ds-sc2", CrewId::Dana, "Monthly recap", t))
                    .child(nv_starter_chip("ds-sc3", CrewId::Sora, "Promo deck", t)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(14.0))
                    .child(
                        nv_card(NvCardElevation::Flat, NvCardPadding::Sm, t)
                            .w(px(300.0))
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(nv_crew_row(
                                "ds-cr1",
                                "Nomi",
                                Some("Team lead"),
                                "Ready to ship v3",
                                "14:26",
                                CrewId::Nomi,
                                None,
                                CrewRowStatus::NeedsYou,
                                true,
                                t,
                            ))
                            .child(nv_crew_row(
                                "ds-cr2",
                                "launch_room",
                                Some("Crew room"),
                                "Koda: Receipt page ready",
                                "14:18",
                                CrewId::Nomi,
                                Some(&[CrewId::Nomi, CrewId::Koda, CrewId::Dana, CrewId::Sora]),
                                CrewRowStatus::Unread(3),
                                false,
                                t,
                            )),
                    )
                    .child(
                        div()
                            .w(px(260.0))
                            .child(nv_plan_card("ds-pc", "Local Host", "Manage", 0.62, "62% ready", "0 mobile", t)),
                    ),
            )
            .child(Self::ds_section("SYSTEM STATES", t))
            .child(nv_state_banner(NvStateKind::Empty, "Nothing here yet", Some("Start a chat with your crew or add your first plugin.".into()), None, t))
            .child(nv_state_banner(NvStateKind::Loading, "Loading", None, None, t))
            .child(nv_state_banner(NvStateKind::Offline, "Offline — changes queued locally", Some("Messages send automatically once connection returns.".into()), None, t))
            .child(nv_state_banner(NvStateKind::Error, "Could not reach endpoint", Some("Check that Ollama is running on localhost and try again.".into()), None, t))
            .child(nv_state_banner(NvStateKind::Cost, "Local run — zero API credits", Some("Executed directly on your machine via Ollama.".into()), None, t))
    }

    fn fill_ds_chat(
        &self,
        body: gpui::Div,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let steps = vec![
            ThinkingStepView {
                kind: ThinkingStepKind::Read,
                tool: "Read".into(),
                target: Some("src/routes/checkout/+page.svelte".into()),
                detail: Some("Inspected payment banner layout and mobile button stacking.".into()),
                duration: Some("0.4s".into()),
                added: None,
                removed: None,
                chips: vec![],
                is_done: true,
                is_error: false,
            },
            ThinkingStepView {
                kind: ThinkingStepKind::Edit,
                tool: "Edited".into(),
                target: Some("src/lib/qris/ReceiptCard.svelte".into()),
                detail: None,
                duration: Some("1.2s".into()),
                added: Some(24),
                removed: Some(6),
                chips: vec!["Mobile 44px CTA".into(), "Tabular totals".into()],
                is_done: true,
                is_error: false,
            },
            ThinkingStepView {
                kind: ThinkingStepKind::Search,
                tool: "Searched".into(),
                target: Some("QRIS settlement notes".into()),
                detail: None,
                duration: Some("0.8s".into()),
                added: None,
                removed: None,
                chips: vec!["bca-sep-2026.pdf".into()],
                is_done: true,
                is_error: false,
            },
            ThinkingStepView {
                kind: ThinkingStepKind::Run,
                tool: "Checked build".into(),
                target: Some("cargo clippy".into()),
                detail: Some("0 errors, 0 warnings.".into()),
                duration: Some("1.6s".into()),
                added: None,
                removed: None,
                chips: vec![],
                is_done: true,
                is_error: false,
            },
        ];
        let (tl_trig, tl_panel) = nv_thinking_timeline(
            "ds-chat-tl",
            "Worked for 4s",
            &steps,
            self.state.demo_thinking_open,
            false,
            t,
        );

        let follow_ups = div()
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .child(nv_choice_chip("ds-fu-1", "Preview on mobile", None, false, t))
            .child(nv_choice_chip("ds-fu-2", "Add invoice export", None, false, t))
            .child(nv_choice_chip("ds-fu-3", "Review diff", None, false, t))
            .into_any_element();

        let actions = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(nv_button("ds-ct-cp", "", NvButtonVariant::Ghost, NvButtonSize::Sm, Some(IconName::Copy), None, t))
            .child(nv_button("ds-ct-up", "", NvButtonVariant::Ghost, NvButtonSize::Sm, Some(IconName::ThumbsUp), None, t))
            .child(nv_button("ds-ct-dn", "", NvButtonVariant::Ghost, NvButtonSize::Sm, Some(IconName::ThumbsDown), None, t))
            .into_any_element();

        let todos = vec![
            TodoItemView { text: "Update receipt card spacing".into(), state: TodoItemState::Done },
            TodoItemView { text: "Verify totals match line items".into(), state: TodoItemState::Running },
            TodoItemView { text: "Run build & visual check".into(), state: TodoItemState::Waiting },
        ];

        let plan_steps = vec![
            PlanStepView { label: "Audit existing checkout layout".into(), state: TodoItemState::Done, owner: Some(CrewId::Sora), added: false },
            PlanStepView { label: "Add receipt QR block & copy action".into(), state: if self.state.demo_plan_state == PlanRunState::Active { TodoItemState::Running } else if self.state.demo_plan_state == PlanRunState::Done { TodoItemState::Done } else { TodoItemState::Waiting }, owner: Some(CrewId::Koda), added: true },
            PlanStepView { label: "Verify mobile 390px reflow".into(), state: if self.state.demo_plan_state == PlanRunState::Done { TodoItemState::Done } else { TodoItemState::Waiting }, owner: Some(CrewId::Nomi), added: false },
        ];

        let plan_footer = match self.state.demo_plan_state {
            PlanRunState::Proposed => div()
                .flex()
                .gap(px(8.0))
                .child(
                    nv_button("ds-pl-reset", "Change plan", NvButtonVariant::Secondary, NvButtonSize::Sm, None, None, t)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.toast_message = Some("Opened plan editor".into());
                            cx.notify();
                        })),
                )
                .child(
                    nv_button("ds-pl-start", "Start plan", NvButtonVariant::Primary, NvButtonSize::Sm, Some(IconName::ArrowRight), None, t)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.demo_plan_state = PlanRunState::Active;
                            cx.notify();
                        })),
                )
                .into_any_element(),
            PlanRunState::Active => div()
                .flex()
                .gap(px(8.0))
                .child(
                    nv_button("ds-pl-stop", "Stop", NvButtonVariant::Danger, NvButtonSize::Sm, None, None, t)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.demo_plan_state = PlanRunState::Stopped;
                            cx.notify();
                        })),
                )
                .child(
                    nv_button("ds-pl-done", "Finish", NvButtonVariant::Primary, NvButtonSize::Sm, Some(IconName::Check), None, t)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.demo_plan_state = PlanRunState::Done;
                            cx.notify();
                        })),
                )
                .into_any_element(),
            _ => nv_button("ds-pl-again", "Reset demo", NvButtonVariant::Secondary, NvButtonSize::Sm, None, None, t)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.demo_plan_state = PlanRunState::Proposed;
                    cx.notify();
                }))
                .into_any_element(),
        };

        body.child(Self::ds_section("USER BUBBLE WITH ATTACHMENTS", t))
            .child(nv_user_turn(
                "Please review this receipt layout and summarize what changed.",
                &["receipt-scan.pdf".into(), "layout-notes.md".into()],
                Some("14:04".into()),
                t,
            ))
            .child(Self::ds_section("THINKING TIMELINE, REPLY, ACTIONS & FOLLOW-UPS", t))
            .child(nv_crew_turn(
                CrewId::Koda,
                "Koda",
                Some("Builder"),
                Some("Worked for 4s".into()),
                vec![
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(tl_trig.on_click(cx.listener(|this, _, _, cx| {
                            this.state.demo_thinking_open = !this.state.demo_thinking_open;
                            cx.notify();
                        })))
                        .when_some(tl_panel, |d, p| d.child(p))
                        .into_any_element(),
                    div()
                        .text_size(px(14.0))
                        .text_color(t.text)
                        .child("Updated the receipt card spacing, aligned tabular totals, and kept the build clean with zero warnings.")
                        .into_any_element(),
                ],
                Some(actions),
                Some(follow_ups),
                t,
            ))
            .child(Self::ds_section("TODO CHECKLIST & PLAN RUN CARD", t))
            .child(nv_todo_card(CrewId::Nomi, "Release checklist", &todos, t))
            .child(nv_plan_run_card("Checkout v3 rollout", 2, self.state.demo_plan_state, &plan_steps, Some(plan_footer), t))
            .child(nv_task_progress_card("Indexing workspace files", "42 of 68 files processed", 0.62, "~12s left", t))
            .child(Self::ds_section("THREAD DIVIDERS & RUN STATES", t))
            .child(nv_summary_divider("14 earlier messages summarized", t))
            .child(nv_run_state_banner(
                NvRunStateKind::Stopped,
                "Paused by you",
                "2 steps completed · 1 step ready to resume.",
                Some(nv_button("ds-rs-res", "Resume", NvButtonVariant::Primary, NvButtonSize::Sm, None, None, t).into_any_element()),
                t,
            ))
            .child(nv_run_state_banner(
                NvRunStateKind::Failed,
                "Could not reach local model",
                "Start Ollama and retry to continue this turn.",
                Some(nv_button("ds-rs-ret", "Retry", NvButtonVariant::Secondary, NvButtonSize::Sm, None, None, t).into_any_element()),
                t,
            ))
    }

    fn fill_ds_code_diff(
        &self,
        body: gpui::Div,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let art_tab = self.state.demo_artifact_tab;
        let art_tabs = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                nv_button(
                    "ds-art-prev",
                    "Preview",
                    if art_tab == ArtifactViewTab::Preview { NvButtonVariant::Secondary } else { NvButtonVariant::Ghost },
                    NvButtonSize::Sm,
                    None,
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.demo_artifact_tab = ArtifactViewTab::Preview;
                    cx.notify();
                })),
            )
            .child(
                nv_button(
                    "ds-art-code",
                    "Code",
                    if art_tab == ArtifactViewTab::Code { NvButtonVariant::Secondary } else { NvButtonVariant::Ghost },
                    NvButtonSize::Sm,
                    None,
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.demo_artifact_tab = ArtifactViewTab::Code;
                    cx.notify();
                })),
            )
            .child(
                nv_button("ds-art-cp", "Copy", NvButtonVariant::Ghost, NvButtonSize::Sm, Some(IconName::Copy), None, t)
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string("<section class=\"qris-banner\">Pay with QRIS</section>".into()));
                        this.state.toast_message = Some("Copied artifact snippet".into());
                        cx.notify();
                    })),
            )
            .into_any_element();

        let created_file = DiffFileView {
            path: "src/lib/qris/ReceiptBanner.rs".into(),
            status: DiffFileStatus::Created,
            lines: vec![
                DiffLine { kind: DiffLineKind::Add, old_line: None, new_line: Some(1), text: "pub fn receipt_banner() -> &'static str {".into() },
                DiffLine { kind: DiffLineKind::Add, old_line: None, new_line: Some(2), text: "    \"Instant QRIS · Zero admin fee\"".into() },
                DiffLine { kind: DiffLineKind::Add, old_line: None, new_line: Some(3), text: "}".into() },
            ],
        };
        let edited_file = DiffFileView {
            path: "src/views/chat.rs".into(),
            status: DiffFileStatus::Edited,
            lines: vec![
                DiffLine { kind: DiffLineKind::Context, old_line: Some(41), new_line: Some(41), text: "let is_busy = !is_channel && phase != Idle;".into() },
                DiffLine { kind: DiffLineKind::Del, old_line: Some(42), new_line: None, text: "let gap = px(8.0);".into() },
                DiffLine { kind: DiffLineKind::Add, old_line: None, new_line: Some(42), text: "let gap = px(12.0);".into() },
                DiffLine { kind: DiffLineKind::Add, old_line: None, new_line: Some(43), text: "let console_bar = nv_build_console(...);".into() },
            ],
        };

        let c_key_1 = "demo-f1".to_owned();
        let c_key_2 = "demo-f2".to_owned();
        let f1_collapsed = self.state.collapsed_files.contains(&c_key_1);
        let f2_collapsed = self.state.collapsed_files.contains(&c_key_2);
        let (f1_head, f1_body) = nv_file_diff_card("ds-df-1", &created_file, f1_collapsed, t);
        let (f2_head, f2_body) = nv_file_diff_card("ds-df-2", &edited_file, f2_collapsed, t);

        let shell_open = self.state.expanded_shell_outputs.contains("ds-sh-1");
        let console_lines = vec![
            ConsoleLineView { time: "14:04:01".into(), level: ConsoleLevel::Info, text: "cargo test -p nomibot-desktop".into() },
            ConsoleLineView { time: "14:04:03".into(), level: ConsoleLevel::Ok, text: "12 passed; 0 failed; clippy 0 warnings".into() },
            ConsoleLineView { time: "14:04:04".into(), level: ConsoleLevel::Ok, text: "Host gateway listening on http://127.0.0.1:7420".into() },
        ];
        let (c_bar, c_body) = nv_build_console("ds-console", &console_lines, self.state.demo_console_open, t);

        body.child(Self::ds_section("ARTIFACT PREVIEW & PROJECT LAUNCH", t))
            .child(nv_artifact_preview_card(
                "QRIS Receipt Banner",
                "Live component",
                "Pay fast with QRIS · Zero admin fee",
                "Scan directly from the counter or auto-confirm straight into the digital receipt.",
                "<section class=\"qris-banner\">\n  <h3>Pay fast with QRIS</h3>\n</section>",
                art_tab,
                art_tabs,
                Some(nv_button("ds-art-open", "Open Preview", NvButtonVariant::Primary, NvButtonSize::Sm, None, Some(IconName::ExternalLink), t).into_any_element()),
                t,
            ))
            .child(nv_project_launch_card(
                "Warung Kopi Kita",
                "Live · v3",
                "127.0.0.1:7420",
                nv_button("ds-proj-open", "Open", NvButtonVariant::Secondary, NvButtonSize::Sm, None, Some(IconName::ExternalLink), t).into_any_element(),
                t,
            ))
            .child(Self::ds_section("FILE CREATION, FILE EDIT & UNIFIED DIFF", t))
            .child(
                nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(f1_head.on_click(cx.listener(move |this, _, _, cx| {
                        this.state.toggle_diff_file(c_key_1.clone());
                        cx.notify();
                    })))
                    .when_some(f1_body, |d, b| d.child(b)),
            )
            .child(
                nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(f2_head.on_click(cx.listener(move |this, _, _, cx| {
                        this.state.toggle_diff_file(c_key_2.clone());
                        cx.notify();
                    })))
                    .when_some(f2_body, |d, b| d.child(b)),
            )
            .child(Self::ds_section("CODE SNIPPET, SHELL LOG & CONSOLE", t))
            .child(nv_code_snippet_card(
                "polar_points.rs",
                Some("Rust"),
                "let r = RADIUS * (1.0 + amplitude * (lobes * (theta - phase)).cos());",
                nv_button("ds-sn-cp", "Copy", NvButtonVariant::Ghost, NvButtonSize::Sm, Some(IconName::Copy), None, t).into_any_element(),
                t,
            ))
            .child(
                div()
                    .id("ds-sh-wrap")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.toggle_shell_output("ds-sh-1".into());
                        cx.notify();
                    }))
                    .child(nv_shell_output_card(
                        "ds-sh-1",
                        "Checked workspace tests",
                        Some("test result: ok. 12 passed; 0 failed.".into()),
                        false,
                        shell_open,
                        t,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(c_bar.on_click(cx.listener(|this, _, _, cx| {
                        this.state.demo_console_open = !this.state.demo_console_open;
                        cx.notify();
                    })))
                    .when_some(c_body, |d, b| d.child(b)),
            )
    }

    fn fill_ds_actions(
        &self,
        body: gpui::Div,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let ap_tone = match self.state.demo_approval_state {
            ApprovalStatus::Pending => NvBadgeTone::Warn,
            ApprovalStatus::Accepted => NvBadgeTone::Accent,
            ApprovalStatus::Declined => NvBadgeTone::Danger,
            ApprovalStatus::Expired => NvBadgeTone::Neutral,
        };
        let ap_label = match self.state.demo_approval_state {
            ApprovalStatus::Pending => "Waiting for your OK",
            ApprovalStatus::Accepted => "Approved",
            ApprovalStatus::Declined => "Declined",
            ApprovalStatus::Expired => "Expired",
        };
        let ap_footer = if self.state.demo_approval_state == ApprovalStatus::Pending {
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    nv_button("ds-ap-dec", "Decline", NvButtonVariant::Secondary, NvButtonSize::Sm, Some(IconName::Close), None, t)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.demo_approval_state = ApprovalStatus::Declined;
                            cx.notify();
                        })),
                )
                .child(
                    nv_button("ds-ap-acc", "Approve", NvButtonVariant::Primary, NvButtonSize::Sm, Some(IconName::Check), None, t)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.demo_approval_state = ApprovalStatus::Accepted;
                            cx.notify();
                        })),
                )
                .into_any_element()
        } else {
            nv_button("ds-ap-reset", "Reset", NvButtonVariant::Ghost, NvButtonSize::Sm, None, None, t)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.demo_approval_state = ApprovalStatus::Pending;
                    cx.notify();
                }))
                .into_any_element()
        };

        let sel_items = vec![
            SelectionItemView { name: "HTTP Weather Tool".into(), detail: "Read-only forecast endpoint".into(), amount_label: "12 KB".into(), numeric_amount: 12 },
            SelectionItemView { name: "Slack Notifier".into(), detail: "Webhook alert integration".into(), amount_label: "18 KB".into(), numeric_amount: 18 },
            SelectionItemView { name: "SQLite Memory Adapter".into(), detail: "Local hybrid FTS5 + vector".into(), amount_label: "45 KB".into(), numeric_amount: 45 },
        ];
        let (sel_count, sel_total) = selection_running_total(&sel_items, &self.state.demo_selection_checked);
        let mut sel_rows = Vec::new();
        for (i, item) in sel_items.iter().enumerate() {
            let checked = self.state.demo_selection_checked.get(i).copied().unwrap_or(false);
            let is_last = i + 1 == sel_items.len();
            sel_rows.push(
                div()
                    .id(SharedString::from(format!("ds-sel-{i}")))
                    .px(px(16.0))
                    .py(px(11.0))
                    .when(!is_last, |d| d.border_b_1().border_color(t.border))
                    .hover(|s| s.bg(t.surface_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(slot) = this.state.demo_selection_checked.get_mut(i) {
                            *slot = !*slot;
                        }
                        this.state.demo_selection_confirmed = false;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(R_XS))
                                    .border_1()
                                    .border_color(if checked { t.accent } else { t.border_strong })
                                    .bg(if checked { t.accent } else { t.bg })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(checked, |d| {
                                        d.child(gpui_component::Icon::new(IconName::Check).size(px(11.0)).text_color(t.accent_ink))
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(t.text).child(item.name.clone()))
                                    .child(div().text_size(px(11.5)).text_color(t.text_3).child(item.detail.clone())),
                            ),
                    )
                    .child(div().text_size(px(12.0)).text_color(t.text_2).child(item.amount_label.clone()))
                    .into_any_element(),
            );
        }

        let dec_opts = [
            DecisionOptionView {
                title: "Local Ollama".into(),
                summary: "Runs offline with zero per-token cost.".into(),
                pros: vec!["Private on this Mac".into(), "Instant offline access".into()],
                cons: vec!["Smaller context window".into()],
                recommended: true,
            },
            DecisionOptionView {
                title: "Cloud API".into(),
                summary: "Best for complex reasoning and huge files.".into(),
                pros: vec!["Strongest code accuracy".into()],
                cons: vec!["Requires API key".into()],
                recommended: false,
            },
        ];
        let mut dec_boxes = Vec::new();
        for (i, opt) in dec_opts.iter().enumerate() {
            let picked = self.state.demo_decision_pick == Some(i);
            dec_boxes.push(
                nv_decision_option_box(
                    opt,
                    picked,
                    nv_button(
                        SharedString::from(format!("ds-dec-opt-{i}")),
                        if picked { "Selected" } else { "Choose" },
                        if picked { NvButtonVariant::Primary } else { NvButtonVariant::Secondary },
                        NvButtonSize::Sm,
                        None,
                        None,
                        t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.demo_decision_pick = Some(i);
                        cx.notify();
                    }))
                    .into_any_element(),
                    t,
                )
                .into_any_element(),
            );
        }

        body.child(Self::ds_section("APPROVAL & SELECTION", t))
            .child(nv_approval_card(
                CrewId::Nomi,
                "Send monthly recap email",
                "Via Gmail",
                ap_label,
                ap_tone,
                &[
                    ("To".into(), "team@warungkopi.id".into()),
                    ("Subject".into(), "September sales summary".into()),
                ],
                self.state.demo_approval_state == ApprovalStatus::Accepted,
                Some(ap_footer),
                t,
            ))
            .child(nv_selection_card(
                CrewId::Koda,
                "Select plugins to enable for this workspace",
                sel_rows,
                format!("{sel_count} selected · {sel_total} KB total"),
                self.state.demo_selection_confirmed,
                Some(
                    nv_button("ds-sel-confirm", "Confirm selection", NvButtonVariant::Primary, NvButtonSize::Sm, None, None, t)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.demo_selection_confirmed = true;
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
                t,
            ))
            .child(Self::ds_section("CLARIFY, DECISION & ACTION ANSWER", t))
            .child(nv_clarify_card(
                CrewId::Dana,
                "How should we export the recap?",
                Some("Choose one format for the weekly report.".into()),
                false,
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(nv_choice_chip("ds-cl-1", "PDF summary", None, true, t))
                    .child(nv_choice_chip("ds-cl-2", "CSV ledger", None, false, t))
                    .child(nv_choice_chip("ds-cl-3", "Markdown note", None, false, t))
                    .into_any_element(),
                t,
            ))
            .child(nv_decision_card(CrewId::Rena, "Choose default model runtime", dec_boxes, t))
            .child(nv_answer_card(
                "Estimated monthly spend",
                "$0.00 local",
                "Running on Ollama llama3.2 directly on your computer.",
                "Recommended",
                NvBadgeTone::Accent,
                Some(nv_button("ds-ans-btn", "Open Providers", NvButtonVariant::Secondary, NvButtonSize::Sm, None, None, t).into_any_element()),
                t,
            ))
            .child(nv_data_table_card(
                "Crew Runtime Summary",
                &["Crew".into(), "Runtime".into(), "Model".into()],
                &[
                    vec!["Nomi".into(), "Native".into(), "llama3.2".into()],
                    vec!["Koda".into(), "Claude Code".into(), "sonnet".into()],
                    vec!["Kala".into(), "Native".into(), "llama3.2".into()],
                ],
                false,
                t,
            ))
            .child(Self::ds_section("REMINDER, CONNECT, BOUNDARY & LINK ACTIONS", t))
            .child(nv_reminder_action_card(
                "Review weekly Scout digest",
                "Tomorrow · 09:00",
                Some("Weekly"),
                Some("Checks pending follow-ups and workspace health.".into()),
                self.state.demo_reminder_done,
                Some(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(nv_button("ds-rem-snz", "Remind later", NvButtonVariant::Secondary, NvButtonSize::Sm, None, None, t))
                        .child(
                            nv_button("ds-rem-done", if self.state.demo_reminder_done { "Undo" } else { "Done" }, NvButtonVariant::Primary, NvButtonSize::Sm, Some(IconName::Check), None, t)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.demo_reminder_done = !this.state.demo_reminder_done;
                                    cx.notify();
                                })),
                        )
                        .into_any_element(),
                ),
                t,
            ))
            .child(nv_connect_action_card(
                "Connect Obsidian Vault",
                "Expose local markdown notes as read-only context.",
                &["Read notes", "Search tags"],
                nv_button("ds-conn-btn", "Connect", NvButtonVariant::Primary, NvButtonSize::Sm, None, None, t).into_any_element(),
                t,
            ))
            .child(nv_boundary_action_card(
                "Cannot send funds directly",
                "NomiBot keeps payments strictly manual. Here are safer ways your crew can help:",
                &[
                    BoundaryAltView { crew: CrewId::Dana, title: "Draft payment summary".into(), detail: "Prepare exact totals and recipient notes.".into() },
                    BoundaryAltView { crew: CrewId::Kala, title: "Set payment reminder".into(), detail: "Ping you before the invoice due date.".into() },
                ],
                t,
            ))
            .child(nv_link_action_card(
                "docs.nomibot.local",
                "Building Custom WASM & HTTP Tools",
                "Declarative plugin manifest format, sandbox limits, and MCP scopes.",
                t,
            ))
    }

    fn fill_ds_media(
        &self,
        body: gpui::Div,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let citations = vec![
            CitationItem {
                index: 1,
                title: "NomiBot Plugin Architecture".into(),
                detail: "docs.nomibot.local/plugins".into(),
                kind: CitationKind::Web,
                pages: vec![],
            },
            CitationItem {
                index: 2,
                title: "bca-sep-2026.pdf".into(),
                detail: "Uploaded receipt ledger".into(),
                kind: CitationKind::File,
                pages: vec![4, 9],
            },
        ];
        let (cit_trig, cit_panel) = nv_citations_block("ds-cit", &citations, self.state.demo_citations_open, t);

        let play_btn = div()
            .id("ds-voice-play")
            .w(px(36.0))
            .h(px(36.0))
            .flex_shrink_0()
            .rounded(px(R_PILL))
            .bg(t.accent)
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.demo_voice_playing = !this.state.demo_voice_playing;
                cx.notify();
            }))
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.accent_ink)
                    .child(if self.state.demo_voice_playing { "II" } else { "▶" }),
            )
            .into_any_element();

        let tr_toggle = nv_button(
            "ds-voice-tr",
            if self.state.demo_voice_transcript_open { "Hide transcript" } else { "Transcript" },
            NvButtonVariant::Ghost,
            NvButtonSize::Sm,
            None,
            None,
            t,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.demo_voice_transcript_open = !this.state.demo_voice_transcript_open;
            cx.notify();
        }))
        .into_any_element();

        let mem_facts = vec![
            "Prefers concise summaries with action bullets.".into(),
            "Primary local model is Ollama llama3.2.".into(),
        ];

        let rm_icon = |id: &'static str| {
            nv_button(id, "", NvButtonVariant::Ghost, NvButtonSize::Sm, Some(IconName::Close), None, t)
                .into_any_element()
        };

        body.child(Self::ds_section("VOICE MESSAGE & TRANSCRIPT", t))
            .child(nv_voice_block(
                "Morning briefing",
                if self.state.demo_voice_playing { "0:18 / 0:42" } else { "0:00 / 0:42" },
                "Good morning! Two follow-ups are due today, the local host gateway is running cleanly, and Koda finished the checkout receipt update with zero build warnings.",
                self.state.demo_voice_playing,
                self.state.demo_voice_transcript_open,
                play_btn,
                tr_toggle,
                t,
            ))
            .child(Self::ds_section("CITATIONS & SOURCES", t))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(cit_trig.on_click(cx.listener(|this, _, _, cx| {
                        this.state.demo_citations_open = !this.state.demo_citations_open;
                        cx.notify();
                    })))
                    .when_some(cit_panel, |d, p| d.child(p)),
            )
            .child(Self::ds_section("ATTACHMENTS (ALL 5 FILE CHIP STATES)", t))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(nv_file_chip("report-q3.pdf", "Uploading 64%", FileChipStatus::Uploading(0.64), None, rm_icon("fc-rm-1"), t))
                    .child(nv_file_chip("notes.md", "14 KB · Ready", FileChipStatus::Ready, None, rm_icon("fc-rm-2"), t))
                    .child(nv_file_chip("large-video.mov", "Model may skip video", FileChipStatus::Warning, None, rm_icon("fc-rm-3"), t))
                    .child(nv_file_chip(
                        "scan.png",
                        "Upload paused",
                        FileChipStatus::Failed,
                        Some(nv_button("fc-retry", "Retry", NvButtonVariant::Secondary, NvButtonSize::Sm, None, None, t).into_any_element()),
                        rm_icon("fc-rm-4"),
                        t,
                    ))
                    .child(nv_file_chip("archive.exe", "File type not supported", FileChipStatus::Rejected, None, rm_icon("fc-rm-5"), t)),
            )
            .child(Self::ds_section("MEMORY DISCLOSURE & IMAGE PREVIEW", t))
            .child(
                div()
                    .id("ds-mem-wrap")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.demo_memory_open = !this.state.demo_memory_open;
                        cx.notify();
                    }))
                    .child(nv_memory_chip(
                        "ds-mem-pill",
                        if self.state.demo_memory_undone { "Forgotten" } else { "Saved 2 notes for next time" },
                        &mem_facts,
                        self.state.demo_memory_open,
                        self.state.demo_memory_undone,
                        Some(
                            nv_button(
                                "ds-mem-undo",
                                if self.state.demo_memory_undone { "Restore" } else { "Undo" },
                                NvButtonVariant::Ghost,
                                NvButtonSize::Sm,
                                Some(IconName::Undo2),
                                None,
                                t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.demo_memory_undone = !this.state.demo_memory_undone;
                                cx.notify();
                            }))
                            .into_any_element(),
                        ),
                        t,
                    )),
            )
            .child(nv_image_preview_card(
                "Studio Hero Preview",
                "Inset outlined media frame matching Nomi v4 MediaBlock",
                CrewId::Sora,
                t,
            ))
    }
}
