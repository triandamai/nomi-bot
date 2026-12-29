use gpui::{
    div, list, prelude::*, px, relative, AnyElement, ClipboardItem, Context, FontWeight,
    IntoElement, SharedString,
};
use gpui_component::input::Input;
use gpui_component::scroll::ScrollableElement;
use gpui_component::IconName;
use nomibot_core::ApprovalStatus;

use crate::ds::blocks::{
    nv_answer_card, nv_approval_card, nv_artifact_preview_card, nv_boundary_action_card,
    nv_citations_block, nv_clarify_card, nv_code_snippet_card, nv_connect_action_card,
    nv_crew_turn, nv_data_table_card, nv_decision_card, nv_decision_option_box, nv_file_chip,
    nv_file_diff_card, nv_image_preview_card, nv_link_action_card, nv_mascot_cluster,
    nv_memory_chip, nv_plan_run_card, nv_project_launch_card, nv_prompt_composer,
    nv_reminder_action_card, nv_run_state_banner, nv_selection_card, nv_shell_output_card,
    nv_summary_divider, nv_task_progress_card, nv_thinking_timeline, nv_todo_card, nv_user_turn,
    nv_voice_block, selection_running_total, ArtifactViewTab, BoundaryAltView, CitationItem,
    CitationKind, DecisionOptionView, DiffFileStatus, DiffFileView, DiffLine, DiffLineKind,
    FileChipStatus, NvRunStateKind, PlanRunState, PlanStepView, SelectionItemView,
    ThinkingStepKind, ThinkingStepView, TodoItemState, TodoItemView,
};
use crate::ds::primitives::{
    nv_badge, nv_button, nv_card, nv_choice_chip, NvBadgeTone, NvButtonSize, NvButtonVariant,
    NvCardElevation, NvCardPadding,
};
use crate::ds::shells::nv_top_bar;
use crate::ds::tokens::{CrewId, NomiTokens, R_PILL, R_XS, TEXT_BODY, TEXT_META};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_showcase_session(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let members = [CrewId::Nomi, CrewId::Koda, CrewId::Dana, CrewId::Sora];

        let header_leading = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(nv_mascot_cluster(&members))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .whitespace_nowrap()
                                    .child("All Components Session"),
                            )
                            .child(nv_badge("Live", NvBadgeTone::Accent, true, &t)),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_3)
                            .child("Crew room · Interactive demo"),
                    ),
            )
            .into_any_element();

        let header_trailing = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                nv_button(
                    "ss-console-toggle",
                    "Console",
                    if self.state.console_open {
                        NvButtonVariant::Secondary
                    } else {
                        NvButtonVariant::Ghost
                    },
                    NvButtonSize::Sm,
                    Some(IconName::SquareTerminal),
                    None,
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.toggle_console();
                    cx.notify();
                })),
            )
            .child(
                nv_button(
                    "ss-inspector-toggle",
                    "",
                    if self.state.inspector_open {
                        NvButtonVariant::Secondary
                    } else {
                        NvButtonVariant::Ghost
                    },
                    NvButtonSize::Sm,
                    Some(if self.state.inspector_open {
                        IconName::PanelRightClose
                    } else {
                        IconName::PanelRight
                    }),
                    None,
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.toggle_inspector();
                    cx.notify();
                })),
            )
            .into_any_element();

        let total_turns = self.state.showcase_total_turns();
        let visible_turns = self.state.showcase_visible_turns.min(total_turns);
        let has_more = visible_turns < total_turns;
        let item_count = visible_turns + usize::from(has_more);

        if self.showcase_list.item_count() != item_count {
            self.showcase_list.reset(item_count);
        }

        let view = cx.entity().clone();
        let list_el = list(self.showcase_list.clone(), move |ix, _window, cx| {
            view.update(cx, |this, cx| {
                this.render_showcase_list_item(ix, visible_turns, total_turns, cx)
            })
        })
        .size_full();

        let header_slot = self.render_attachments_strip(cx);
        let (tb_left, tb_right) = self.render_composer_toolbars("Send", cx);
        let composer = nv_prompt_composer(
            false,
            header_slot,
            Input::new(&self.composer).appearance(false).into_any_element(),
            tb_left,
            tb_right,
            false,
            &t,
        );

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(nv_top_bar(header_leading, header_trailing, true, &t))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .w_full()
                    .relative()
                    .child(list_el)
                    .vertical_scrollbar(&self.showcase_list),
            )
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .flex()
                    .justify_center()
                    .px(px(20.0))
                    .pt(px(8.0))
                    .pb(px(14.0))
                    .child(div().w_full().max_w(px(760.0)).child(composer)),
            )
    }

    fn render_showcase_list_item(
        &self,
        ix: usize,
        visible_turns: usize,
        total_turns: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let content: AnyElement = match ix {
            0 => nv_user_turn(
                "Hey crew — let's do a full v3 readiness check for the Warung Kopi receipt flow, summarize our September ledger, and show every component in one thread.",
                &["receipt-scan.pdf".into(), "release-notes.md".into()],
                Some("14:02".into()),
                &t,
            )
            .into_any_element(),
            1 => self.render_showcase_koda_turn(&t, cx),
            2 => self.render_showcase_nomi_turn(&t, cx),
            3 => self.render_showcase_dana_turn(&t, cx),
            4 => self.render_showcase_kala_rena_turn(&t, cx),
            idx if idx < visible_turns => {
                let (text, atts) = &self.state.showcase_extra_messages[idx - 5];
                nv_user_turn(text.clone(), atts, Some("Now".into()), &t).into_any_element()
            }
            _ => nv_card(NvCardElevation::Flat, NvCardPadding::Sm, &t)
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .text_color(t.text_2)
                        .child(format!("Showing {visible_turns} of {total_turns} turns")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            nv_button(
                                "ss-show-all",
                                "Show all",
                                NvButtonVariant::Ghost,
                                NvButtonSize::Sm,
                                None,
                                None,
                                &t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.show_all_showcase_turns();
                                cx.notify();
                            })),
                        )
                        .child(
                            nv_button(
                                "ss-load-more",
                                "Load more",
                                NvButtonVariant::Secondary,
                                NvButtonSize::Sm,
                                None,
                                None,
                                &t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.load_more_showcase_turns();
                                cx.notify();
                            })),
                        ),
                )
                .into_any_element(),
        };

        div()
            .w_full()
            .flex()
            .justify_center()
            .px(px(28.0))
            .pt(if ix == 0 { px(24.0) } else { px(0.0) })
            .pb(px(22.0))
            .child(div().w_full().max_w(px(704.0)).child(content))
            .into_any_element()
    }

    fn render_showcase_koda_turn(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let steps = vec![
            ThinkingStepView {
                kind: ThinkingStepKind::Read,
                tool: "Read".into(),
                target: Some("src/routes/checkout/+page.svelte".into()),
                detail: Some("Inspected QRIS banner layout and mobile button stacking.".into()),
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
                chips: vec!["release-notes.md".into()],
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
            "ss-koda-tl",
            "Worked for 4s",
            &steps,
            self.state.demo_thinking_open,
            false,
            t,
        );

        let art_tab = self.state.demo_artifact_tab;
        let art_tabs = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                nv_button(
                    "ss-art-prev",
                    "Preview",
                    if art_tab == ArtifactViewTab::Preview {
                        NvButtonVariant::Secondary
                    } else {
                        NvButtonVariant::Ghost
                    },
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
                    "ss-art-code",
                    "Code",
                    if art_tab == ArtifactViewTab::Code {
                        NvButtonVariant::Secondary
                    } else {
                        NvButtonVariant::Ghost
                    },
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
                nv_button(
                    "ss-art-cp",
                    "Copy",
                    NvButtonVariant::Ghost,
                    NvButtonSize::Sm,
                    Some(IconName::Copy),
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        "<section class=\"qris-banner\">\n  <h3>Pay fast with QRIS</h3>\n</section>".into(),
                    ));
                    this.state.toast_message = Some("Copied artifact snippet".into());
                    cx.notify();
                })),
            )
            .into_any_element();

        let created_file = DiffFileView {
            path: "src/lib/qris/ReceiptBanner.rs".into(),
            status: DiffFileStatus::Created,
            lines: vec![
                DiffLine {
                    kind: DiffLineKind::Add,
                    old_line: None,
                    new_line: Some(1),
                    text: "pub fn receipt_banner() -> &'static str {".into(),
                },
                DiffLine {
                    kind: DiffLineKind::Add,
                    old_line: None,
                    new_line: Some(2),
                    text: "    \"Instant QRIS · Zero admin fee\"".into(),
                },
                DiffLine {
                    kind: DiffLineKind::Add,
                    old_line: None,
                    new_line: Some(3),
                    text: "}".into(),
                },
            ],
        };
        let edited_file = DiffFileView {
            path: "src/views/chat.rs".into(),
            status: DiffFileStatus::Edited,
            lines: vec![
                DiffLine {
                    kind: DiffLineKind::Context,
                    old_line: Some(41),
                    new_line: Some(41),
                    text: "let is_busy = !is_channel && phase != Idle;".into(),
                },
                DiffLine {
                    kind: DiffLineKind::Del,
                    old_line: Some(42),
                    new_line: None,
                    text: "let gap = px(8.0);".into(),
                },
                DiffLine {
                    kind: DiffLineKind::Add,
                    old_line: None,
                    new_line: Some(42),
                    text: "let gap = px(12.0);".into(),
                },
                DiffLine {
                    kind: DiffLineKind::Add,
                    old_line: None,
                    new_line: Some(43),
                    text: "let console_bar = nv_build_console(...);".into(),
                },
            ],
        };
        let deleted_file = DiffFileView {
            path: "src/legacy/old_banner.rs".into(),
            status: DiffFileStatus::Deleted,
            lines: vec![
                DiffLine {
                    kind: DiffLineKind::Del,
                    old_line: Some(1),
                    new_line: None,
                    text: "pub fn legacy_banner() { /* replaced by QRIS card */ }".into(),
                },
            ],
        };

        let k1 = "ss-diff-created".to_owned();
        let k2 = "ss-diff-edited".to_owned();
        let k3 = "ss-diff-deleted".to_owned();
        let f1_col = self.state.collapsed_files.contains(&k1);
        let f2_col = self.state.collapsed_files.contains(&k2);
        let f3_col = self.state.collapsed_files.contains(&k3);
        let (f1_h, f1_b) = nv_file_diff_card("ss-df-1", &created_file, f1_col, t);
        let (f2_h, f2_b) = nv_file_diff_card("ss-df-2", &edited_file, f2_col, t);
        let (f3_h, f3_b) = nv_file_diff_card("ss-df-3", &deleted_file, f3_col, t);

        let shell_open = self.state.expanded_shell_outputs.contains("ss-sh-1");
        let snippet_text = "let r = RADIUS * (1.0 + amplitude * (lobes * (theta - phase)).cos());";

        let msg_key = "ss-koda-msg".to_owned();
        let fb = self.state.message_feedback.get(&msg_key).copied();
        let k_up = msg_key.clone();
        let k_dn = msg_key.clone();

        let actions = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                nv_button(
                    "ss-koda-cp",
                    "",
                    NvButtonVariant::Ghost,
                    NvButtonSize::Sm,
                    Some(IconName::Copy),
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        "Updated the QRIS receipt banner, replaced the legacy card, and verified the workspace tests.".into(),
                    ));
                    this.state.toast_message = Some("Copied Koda's reply".into());
                    cx.notify();
                })),
            )
            .child(
                nv_button(
                    "ss-koda-up",
                    "",
                    if fb == Some(true) {
                        NvButtonVariant::Secondary
                    } else {
                        NvButtonVariant::Ghost
                    },
                    NvButtonSize::Sm,
                    Some(IconName::ThumbsUp),
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.set_message_feedback(k_up.clone(), true);
                    cx.notify();
                })),
            )
            .child(
                nv_button(
                    "ss-koda-dn",
                    "",
                    if fb == Some(false) {
                        NvButtonVariant::Secondary
                    } else {
                        NvButtonVariant::Ghost
                    },
                    NvButtonSize::Sm,
                    Some(IconName::ThumbsDown),
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.set_message_feedback(k_dn.clone(), false);
                    cx.notify();
                })),
            )
            .into_any_element();

        let follow_ups = [
            "Preview on mobile",
            "Add invoice export",
            "Review diff",
        ];
        let mut fu_row = div().flex().flex_wrap().gap(px(6.0));
        for (i, label) in follow_ups.into_iter().enumerate() {
            let owned = label.to_owned();
            fu_row = fu_row.child(
                nv_choice_chip(SharedString::from(format!("ss-fu-{i}")), label, None, false, t)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state
                            .showcase_extra_messages
                            .push((owned.clone(), Vec::new()));
                        this.state.show_all_showcase_turns();
                        let total = this.state.showcase_total_turns();
                        this.showcase_list.reset(total);
                        this.showcase_list
                            .scroll_to_reveal_item(total.saturating_sub(1));
                        cx.notify();
                    })),
            );
        }

        nv_crew_turn(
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
                    .text_size(px(TEXT_BODY))
                    .line_height(relative(1.55))
                    .text_color(t.text)
                    .child("Updated the QRIS receipt banner, removed the legacy layout, and kept the build clean with zero warnings. Here is the live preview, launch card, file changes, and command log.")
                    .into_any_element(),
                nv_artifact_preview_card(
                    "QRIS Receipt Banner",
                    "Live component",
                    "Pay fast with QRIS · Zero admin fee",
                    "Scan directly from the counter or auto-confirm straight into the digital receipt.",
                    "<section class=\"qris-banner\">\n  <h3>Pay fast with QRIS</h3>\n</section>",
                    art_tab,
                    art_tabs,
                    Some(
                        nv_button(
                            "ss-art-open",
                            "Open Preview",
                            NvButtonVariant::Primary,
                            NvButtonSize::Sm,
                            None,
                            Some(IconName::ExternalLink),
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.toast_message = Some("Opened live artifact preview".into());
                            cx.notify();
                        }))
                        .into_any_element(),
                    ),
                    t,
                )
                .into_any_element(),
                nv_project_launch_card(
                    "Warung Kopi Kita",
                    "Live · v3",
                    self.state.gateway_addr.clone(),
                    nv_button(
                        "ss-proj-open",
                        "Open",
                        NvButtonVariant::Secondary,
                        NvButtonSize::Sm,
                        None,
                        Some(IconName::ExternalLink),
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.toast_message = Some("Opened Warung Kopi Kita".into());
                        cx.notify();
                    }))
                    .into_any_element(),
                    t,
                )
                .into_any_element(),
                nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(f1_h.on_click(cx.listener(move |this, _, _, cx| {
                        this.state.toggle_diff_file(k1.clone());
                        cx.notify();
                    })))
                    .when_some(f1_b, |d, b| d.child(b))
                    .into_any_element(),
                nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(f2_h.on_click(cx.listener(move |this, _, _, cx| {
                        this.state.toggle_diff_file(k2.clone());
                        cx.notify();
                    })))
                    .when_some(f2_b, |d, b| d.child(b))
                    .into_any_element(),
                nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(f3_h.on_click(cx.listener(move |this, _, _, cx| {
                        this.state.toggle_diff_file(k3.clone());
                        cx.notify();
                    })))
                    .when_some(f3_b, |d, b| d.child(b))
                    .into_any_element(),
                nv_code_snippet_card(
                    "polar_points.rs",
                    Some("Rust"),
                    snippet_text,
                    nv_button(
                        "ss-sn-cp",
                        "Copy",
                        NvButtonVariant::Ghost,
                        NvButtonSize::Sm,
                        Some(IconName::Copy),
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(snippet_text.into()));
                        this.state.toast_message = Some("Copied code snippet".into());
                        cx.notify();
                    }))
                    .into_any_element(),
                    t,
                )
                .into_any_element(),
                div()
                    .id("ss-sh-wrap")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.toggle_shell_output("ss-sh-1".into());
                        cx.notify();
                    }))
                    .child(nv_shell_output_card(
                        "ss-sh-1",
                        "Checked workspace tests",
                        Some("test result: ok. 13 passed; 0 failed.".into()),
                        false,
                        shell_open,
                        t,
                    ))
                    .into_any_element(),
            ],
            Some(actions),
            Some(fu_row.into_any_element()),
            t,
        )
        .into_any_element()
    }

    fn render_showcase_nomi_turn(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let todos = vec![
            TodoItemView {
                text: "Update receipt card spacing".into(),
                state: TodoItemState::Done,
            },
            TodoItemView {
                text: "Verify totals match line items".into(),
                state: TodoItemState::Running,
            },
            TodoItemView {
                text: "Run build & visual check".into(),
                state: TodoItemState::Waiting,
            },
        ];

        let plan_steps = vec![
            PlanStepView {
                label: "Audit existing checkout layout".into(),
                state: TodoItemState::Done,
                owner: Some(CrewId::Sora),
                added: false,
            },
            PlanStepView {
                label: "Add receipt QR block & copy action".into(),
                state: if self.state.demo_plan_state == PlanRunState::Active {
                    TodoItemState::Running
                } else if self.state.demo_plan_state == PlanRunState::Done {
                    TodoItemState::Done
                } else {
                    TodoItemState::Waiting
                },
                owner: Some(CrewId::Koda),
                added: true,
            },
            PlanStepView {
                label: "Verify mobile 390px reflow".into(),
                state: if self.state.demo_plan_state == PlanRunState::Done {
                    TodoItemState::Done
                } else {
                    TodoItemState::Waiting
                },
                owner: Some(CrewId::Nomi),
                added: false,
            },
        ];

        let plan_footer = match self.state.demo_plan_state {
            PlanRunState::Proposed => div()
                .flex()
                .gap(px(8.0))
                .child(
                    nv_button(
                        "ss-pl-edit",
                        "Change plan",
                        NvButtonVariant::Secondary,
                        NvButtonSize::Sm,
                        None,
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.toast_message = Some("Opened plan editor".into());
                        cx.notify();
                    })),
                )
                .child(
                    nv_button(
                        "ss-pl-start",
                        "Start plan",
                        NvButtonVariant::Primary,
                        NvButtonSize::Sm,
                        Some(IconName::ArrowRight),
                        None,
                        t,
                    )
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
                    nv_button(
                        "ss-pl-stop",
                        "Stop",
                        NvButtonVariant::Danger,
                        NvButtonSize::Sm,
                        None,
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.demo_plan_state = PlanRunState::Stopped;
                        cx.notify();
                    })),
                )
                .child(
                    nv_button(
                        "ss-pl-done",
                        "Finish",
                        NvButtonVariant::Primary,
                        NvButtonSize::Sm,
                        Some(IconName::Check),
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.demo_plan_state = PlanRunState::Done;
                        cx.notify();
                    })),
                )
                .into_any_element(),
            _ => nv_button(
                "ss-pl-reset",
                "Reset plan",
                NvButtonVariant::Secondary,
                NvButtonSize::Sm,
                None,
                None,
                t,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.demo_plan_state = PlanRunState::Proposed;
                cx.notify();
            }))
            .into_any_element(),
        };

        nv_crew_turn(
            CrewId::Nomi,
            "Nomi",
            Some("Team lead"),
            Some("2s".into()),
            vec![
                div()
                    .text_size(px(TEXT_BODY))
                    .line_height(relative(1.55))
                    .text_color(t.text)
                    .child("Here is the shared rollout checklist, live plan card, indexing progress, and how paused or failed runs surface in the thread.")
                    .into_any_element(),
                nv_todo_card(CrewId::Nomi, "Release checklist", &todos, t).into_any_element(),
                nv_plan_run_card(
                    "Checkout v3 rollout",
                    2,
                    self.state.demo_plan_state,
                    &plan_steps,
                    Some(plan_footer),
                    t,
                )
                .into_any_element(),
                nv_task_progress_card(
                    "Indexing workspace files",
                    "42 of 68 files processed",
                    0.62,
                    "~12s left",
                    t,
                )
                .into_any_element(),
                nv_summary_divider("14 earlier messages summarized", t).into_any_element(),
                nv_run_state_banner(
                    NvRunStateKind::Stopped,
                    "Paused by you",
                    "2 steps completed · 1 step ready to resume.",
                    Some(
                        nv_button(
                            "ss-rs-resume",
                            "Resume",
                            NvButtonVariant::Primary,
                            NvButtonSize::Sm,
                            None,
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.demo_plan_state = PlanRunState::Active;
                            this.state.toast_message = Some("Resumed rollout plan".into());
                            cx.notify();
                        }))
                        .into_any_element(),
                    ),
                    t,
                )
                .into_any_element(),
                nv_run_state_banner(
                    NvRunStateKind::Failed,
                    "Could not reach local model",
                    "Start Ollama and retry to continue this turn.",
                    Some(
                        nv_button(
                            "ss-rs-retry",
                            "Retry",
                            NvButtonVariant::Secondary,
                            NvButtonSize::Sm,
                            None,
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.toast_message = Some("Retrying local model connection".into());
                            cx.notify();
                        }))
                        .into_any_element(),
                    ),
                    t,
                )
                .into_any_element(),
            ],
            None,
            None,
            t,
        )
        .into_any_element()
    }

    fn render_showcase_dana_turn(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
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
                    nv_button(
                        "ss-ap-dec",
                        "Decline",
                        NvButtonVariant::Secondary,
                        NvButtonSize::Sm,
                        Some(IconName::Close),
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.demo_approval_state = ApprovalStatus::Declined;
                        cx.notify();
                    })),
                )
                .child(
                    nv_button(
                        "ss-ap-acc",
                        "Approve",
                        NvButtonVariant::Primary,
                        NvButtonSize::Sm,
                        Some(IconName::Check),
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.demo_approval_state = ApprovalStatus::Accepted;
                        cx.notify();
                    })),
                )
                .into_any_element()
        } else {
            nv_button(
                "ss-ap-reset",
                "Reset",
                NvButtonVariant::Ghost,
                NvButtonSize::Sm,
                None,
                None,
                t,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.demo_approval_state = ApprovalStatus::Pending;
                cx.notify();
            }))
            .into_any_element()
        };

        let sel_items = vec![
            SelectionItemView {
                name: "HTTP Weather Tool".into(),
                detail: "Read-only forecast endpoint".into(),
                amount_label: "12 KB".into(),
                numeric_amount: 12,
            },
            SelectionItemView {
                name: "Slack Notifier".into(),
                detail: "Webhook alert integration".into(),
                amount_label: "18 KB".into(),
                numeric_amount: 18,
            },
            SelectionItemView {
                name: "SQLite Memory Adapter".into(),
                detail: "Local hybrid FTS5 + vector".into(),
                amount_label: "45 KB".into(),
                numeric_amount: 45,
            },
        ];
        let (sel_count, sel_total) =
            selection_running_total(&sel_items, &self.state.demo_selection_checked);
        let mut sel_rows = Vec::new();
        for (i, item) in sel_items.iter().enumerate() {
            let checked = self
                .state
                .demo_selection_checked
                .get(i)
                .copied()
                .unwrap_or(false);
            let is_last = i + 1 == sel_items.len();
            sel_rows.push(
                div()
                    .id(SharedString::from(format!("ss-sel-{i}")))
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
                                        d.child(
                                            gpui_component::Icon::new(IconName::Check)
                                                .size(px(11.0))
                                                .text_color(t.accent_ink),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(t.text)
                                            .child(item.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_3)
                                            .child(item.detail.clone()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_2)
                            .child(item.amount_label.clone()),
                    )
                    .into_any_element(),
            );
        }

        let clarify_choices = ["PDF summary", "CSV ledger", "Markdown note"];
        let mut clarify_row = div().flex().flex_wrap().gap(px(6.0));
        for (i, choice) in clarify_choices.into_iter().enumerate() {
            let active = self.state.demo_clarify_pick.as_deref() == Some(choice);
            let choice_owned = choice.to_owned();
            clarify_row = clarify_row.child(
                nv_choice_chip(
                    SharedString::from(format!("ss-cl-{i}")),
                    choice,
                    None,
                    active,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.demo_clarify_pick = Some(choice_owned.clone());
                    cx.notify();
                })),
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
                        SharedString::from(format!("ss-dec-opt-{i}")),
                        if picked { "Selected" } else { "Choose" },
                        if picked {
                            NvButtonVariant::Primary
                        } else {
                            NvButtonVariant::Secondary
                        },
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

        nv_crew_turn(
            CrewId::Dana,
            "Dana",
            Some("Finance"),
            Some("1s".into()),
            vec![
                div()
                    .text_size(px(TEXT_BODY))
                    .line_height(relative(1.55))
                    .text_color(t.text)
                    .child("I reconciled the September recap and queued everything that needs your decision before sending.")
                    .into_any_element(),
                nv_approval_card(
                    CrewId::Dana,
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
                )
                .into_any_element(),
                nv_selection_card(
                    CrewId::Koda,
                    "Select plugins to enable for this workspace",
                    sel_rows,
                    format!("{sel_count} selected · {sel_total} KB total"),
                    self.state.demo_selection_confirmed,
                    Some(
                        nv_button(
                            "ss-sel-confirm",
                            "Confirm selection",
                            NvButtonVariant::Primary,
                            NvButtonSize::Sm,
                            None,
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.demo_selection_confirmed = true;
                            cx.notify();
                        }))
                        .into_any_element(),
                    ),
                    t,
                )
                .into_any_element(),
                nv_clarify_card(
                    CrewId::Dana,
                    "How should we export the recap?",
                    Some("Choose one format for the weekly report.".into()),
                    false,
                    clarify_row.into_any_element(),
                    t,
                )
                .into_any_element(),
                nv_decision_card(CrewId::Rena, "Choose default model runtime", dec_boxes, t)
                    .into_any_element(),
                nv_answer_card(
                    "Estimated monthly spend",
                    "$0.00 local",
                    "Running on Ollama llama3.2 directly on your computer.",
                    "Recommended",
                    NvBadgeTone::Accent,
                    Some(
                        nv_button(
                            "ss-ans-btn",
                            "Open Providers",
                            NvButtonVariant::Secondary,
                            NvButtonSize::Sm,
                            None,
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.active_page = crate::state::NavPage::Plugins;
                            this.state.active_plugin_tab = crate::state::PluginTab::Providers;
                            this.state.refresh_all();
                            cx.notify();
                        }))
                        .into_any_element(),
                    ),
                    t,
                )
                .into_any_element(),
                nv_data_table_card(
                    "Crew Runtime Summary",
                    &["Crew".into(), "Runtime".into(), "Model".into()],
                    &[
                        vec!["Nomi".into(), "Native".into(), "llama3.2".into()],
                        vec!["Koda".into(), "Claude Code".into(), "sonnet".into()],
                        vec!["Dana".into(), "Native".into(), "llama3.2".into()],
                    ],
                    false,
                    t,
                )
                .into_any_element(),
            ],
            None,
            None,
            t,
        )
        .into_any_element()
    }

    fn render_showcase_kala_rena_turn(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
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
        let (cit_trig, cit_panel) =
            nv_citations_block("ss-cit", &citations, self.state.demo_citations_open, t);

        let play_btn = div()
            .id("ss-voice-play")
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
                    .child(if self.state.demo_voice_playing {
                        "II"
                    } else {
                        "▶"
                    }),
            )
            .into_any_element();

        let tr_toggle = nv_button(
            "ss-voice-tr",
            if self.state.demo_voice_transcript_open {
                "Hide transcript"
            } else {
                "Transcript"
            },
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
            nv_button(
                id,
                "",
                NvButtonVariant::Ghost,
                NvButtonSize::Sm,
                Some(IconName::Close),
                None,
                t,
            )
            .into_any_element()
        };

        nv_crew_turn(
            CrewId::Rena,
            "Kala & Rena",
            Some("Schedule · Research"),
            Some("3s".into()),
            vec![
                div()
                    .text_size(px(TEXT_BODY))
                    .line_height(relative(1.55))
                    .text_color(t.text)
                    .child("We scheduled the follow-up reminder, linked the plugin docs, attached the morning voice briefing, saved two memory notes, and verified all five attachment states.")
                    .into_any_element(),
                nv_reminder_action_card(
                    "Review weekly Scout digest",
                    "Tomorrow · 09:00",
                    Some("Weekly"),
                    Some("Checks pending follow-ups and workspace health.".into()),
                    self.state.demo_reminder_done,
                    Some(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                nv_button(
                                    "ss-rem-snooze",
                                    "Remind later",
                                    NvButtonVariant::Secondary,
                                    NvButtonSize::Sm,
                                    None,
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.toast_message = Some("Snoozed reminder by 1 hour".into());
                                    cx.notify();
                                })),
                            )
                            .child(
                                nv_button(
                                    "ss-rem-done",
                                    if self.state.demo_reminder_done {
                                        "Undo"
                                    } else {
                                        "Done"
                                    },
                                    NvButtonVariant::Primary,
                                    NvButtonSize::Sm,
                                    Some(IconName::Check),
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.demo_reminder_done = !this.state.demo_reminder_done;
                                    cx.notify();
                                })),
                            )
                            .into_any_element(),
                    ),
                    t,
                )
                .into_any_element(),
                nv_connect_action_card(
                    "Connect Obsidian Vault",
                    "Expose local markdown notes as read-only context.",
                    &["Read notes", "Search tags"],
                    nv_button(
                        "ss-conn-btn",
                        "Connect",
                        NvButtonVariant::Primary,
                        NvButtonSize::Sm,
                        None,
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.toast_message = Some("Opened Obsidian Vault connector".into());
                        cx.notify();
                    }))
                    .into_any_element(),
                    t,
                )
                .into_any_element(),
                nv_boundary_action_card(
                    "Cannot send funds directly",
                    "NomiBot keeps payments strictly manual. Here are safer ways your crew can help:",
                    &[
                        BoundaryAltView {
                            crew: CrewId::Dana,
                            title: "Draft payment summary".into(),
                            detail: "Prepare exact totals and recipient notes.".into(),
                        },
                        BoundaryAltView {
                            crew: CrewId::Kala,
                            title: "Set payment reminder".into(),
                            detail: "Ping you before the invoice due date.".into(),
                        },
                    ],
                    t,
                )
                .into_any_element(),
                nv_link_action_card(
                    "docs.nomibot.local",
                    "Building Custom WASM & HTTP Tools",
                    "Declarative plugin manifest format, sandbox limits, and MCP scopes.",
                    t,
                )
                .into_any_element(),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(cit_trig.on_click(cx.listener(|this, _, _, cx| {
                        this.state.demo_citations_open = !this.state.demo_citations_open;
                        cx.notify();
                    })))
                    .when_some(cit_panel, |d, p| d.child(p))
                    .into_any_element(),
                nv_voice_block(
                    "Morning briefing",
                    if self.state.demo_voice_playing {
                        "0:18 / 0:42"
                    } else {
                        "0:00 / 0:42"
                    },
                    "Good morning! Two follow-ups are due today, the local host gateway is running cleanly, and Koda finished the checkout receipt update with zero build warnings.",
                    self.state.demo_voice_playing,
                    self.state.demo_voice_transcript_open,
                    play_btn,
                    tr_toggle,
                    t,
                )
                .into_any_element(),
                div()
                    .id("ss-mem-wrap")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.demo_memory_open = !this.state.demo_memory_open;
                        cx.notify();
                    }))
                    .child(nv_memory_chip(
                        "ss-mem-pill",
                        if self.state.demo_memory_undone {
                            "Forgotten"
                        } else {
                            "Saved 2 notes for next time"
                        },
                        &mem_facts,
                        self.state.demo_memory_open,
                        self.state.demo_memory_undone,
                        Some(
                            nv_button(
                                "ss-mem-undo",
                                if self.state.demo_memory_undone {
                                    "Restore"
                                } else {
                                    "Undo"
                                },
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
                    ))
                    .into_any_element(),
                nv_image_preview_card(
                    "Studio Hero Preview",
                    "Inset outlined media frame matching Nomi v4 MediaBlock",
                    CrewId::Sora,
                    t,
                )
                .into_any_element(),
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(nv_file_chip(
                        "report-q3.pdf",
                        "Uploading 64%",
                        FileChipStatus::Uploading(0.64),
                        None,
                        rm_icon("ss-fc-rm-1"),
                        t,
                    ))
                    .child(nv_file_chip(
                        "notes.md",
                        "14 KB · Ready",
                        FileChipStatus::Ready,
                        None,
                        rm_icon("ss-fc-rm-2"),
                        t,
                    ))
                    .child(nv_file_chip(
                        "large-video.mov",
                        "Model may skip video",
                        FileChipStatus::Warning,
                        None,
                        rm_icon("ss-fc-rm-3"),
                        t,
                    ))
                    .child(nv_file_chip(
                        "scan.png",
                        "Upload paused",
                        FileChipStatus::Failed,
                        Some(
                            nv_button(
                                "ss-fc-retry",
                                "Retry",
                                NvButtonVariant::Secondary,
                                NvButtonSize::Sm,
                                None,
                                None,
                                t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.toast_message = Some("Retrying scan.png upload".into());
                                cx.notify();
                            }))
                            .into_any_element(),
                        ),
                        rm_icon("ss-fc-rm-4"),
                        t,
                    ))
                    .child(nv_file_chip(
                        "archive.exe",
                        "File type not supported",
                        FileChipStatus::Rejected,
                        None,
                        rm_icon("ss-fc-rm-5"),
                        t,
                    ))
                    .into_any_element(),
            ],
            None,
            None,
            t,
        )
        .into_any_element()
    }
}
