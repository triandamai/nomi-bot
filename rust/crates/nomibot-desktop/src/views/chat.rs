use gpui::{
    bounce, div, ease_in_out, linear_color_stop, linear_gradient, list, point, prelude::*, px,
    relative, Animation, AnimationExt, AnyElement, BoxShadow, ClipboardItem, Context, FontWeight,
    IntoElement, SharedString, Window,
};
use gpui_component::input::Input;
use gpui_component::scroll::ScrollableElement;
use gpui_component::spinner::Spinner;
use gpui_component::text::TextView;
use gpui_component::{IconName, Sizable};
use nomibot_core::{
    AgentPhase, ApprovalDecision, ApprovalStatus, Command, ContentBlock, MessageRole, MessageView,
    QueueAction, StopScope, SubagentStatus, TodoStatus,
};
use std::collections::HashMap;
use std::time::Duration;

use crate::ds::blocks::{
    nv_agent_shape, nv_approval_card, nv_artifact_preview_card, nv_clarify_card,
    nv_connect_action_card, nv_crew_turn, nv_data_table_card, nv_mascot_cluster, nv_plan_run_card,
    nv_prompt_composer, nv_run_state_banner, nv_shell_output_card, nv_starter_chip,
    nv_thinking_timeline, nv_todo_card, nv_user_turn, ArtifactViewTab, NvRunStateKind,
    PlanRunState, PlanStepView, ThinkingStepKind, ThinkingStepView, TodoItemState, TodoItemView,
};
use crate::ds::primitives::{
    nv_badge, nv_button, nv_choice_chip, NvBadgeTone, NvButtonSize, NvButtonVariant,
};
use crate::ds::shells::nv_top_bar;
use crate::ds::tokens::{
    approval_status_label, phase_label, runtime_label, subagent_status_label, CrewId, NomiTokens,
    R_MD, TEXT_BODY, TEXT_META,
};
use crate::state::NavPage;
use super::chrome::role_tag;
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_chat_stage(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let is_channel = self.state.active_page == NavPage::Channels;

        let active_agent = self.state.selected_agent().cloned();
        let active_channel = if is_channel {
            self.state.overview.as_ref().and_then(|o| {
                o.channels
                    .iter()
                    .find(|c| Some(&c.id) == self.state.selected_channel_id.as_ref())
                    .cloned()
            })
        } else {
            None
        };

        let (active_shape, active_tone) = self.state.selected_agent_look();
        let agent_phase = active_agent
            .as_ref()
            .map(|a| a.phase)
            .unwrap_or(AgentPhase::Idle);
        let is_busy = !is_channel
            && !matches!(
                agent_phase,
                AgentPhase::Idle | AgentPhase::Stopped | AgentPhase::Failed
            );

        let header_leading = if is_channel {
            let name = active_channel
                .as_ref()
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "Room".into());
            let members = [CrewId::Nomi, CrewId::Koda, CrewId::Dana, CrewId::Sora];
            div()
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
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text)
                                .truncate()
                                .child(name),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_3)
                                .child("Crew room · shared workspace"),
                        ),
                )
                .into_any_element()
        } else {
            let name = active_agent
                .as_ref()
                .map(|a| a.agent.name.clone())
                .unwrap_or_else(|| "Nomi".into());
            let subtitle = active_agent
                .as_ref()
                .map(|a| {
                    format!(
                        "{} · {}",
                        runtime_label(a.agent.runtime_kind, a.agent.acp_flavor),
                        a.agent.model_id
                    )
                })
                .unwrap_or_default();
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(nv_agent_shape(active_shape, active_tone, 28.0, true))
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
                                        .truncate()
                                        .child(name),
                                )
                                .child(nv_badge(
                                    active_agent
                                        .as_ref()
                                        .map_or("Crew", |a| role_tag(&a.agent)),
                                    NvBadgeTone::Neutral,
                                    false,
                                    &t,
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_3)
                                .truncate()
                                .child(subtitle),
                        ),
                )
                .into_any_element()
        };

        let phase_tone = match agent_phase {
            AgentPhase::Idle => NvBadgeTone::Accent,
            AgentPhase::WaitingApproval | AgentPhase::WaitingAnswer => NvBadgeTone::Warn,
            AgentPhase::Failed => NvBadgeTone::Danger,
            AgentPhase::Thinking | AgentPhase::WritingReply | AgentPhase::Compacting => {
                NvBadgeTone::Violet
            }
            _ => NvBadgeTone::Neutral,
        };

        let header_trailing = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .when(!is_channel, |d| {
                d.child(nv_badge(phase_label(agent_phase), phase_tone, true, &t))
            })
            .when(is_busy, |d| {
                d.child(
                    nv_button(
                        "chat-stop",
                        "Stop",
                        NvButtonVariant::Danger,
                        NvButtonSize::Sm,
                        None,
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let _ = this.state.dispatch(Command::StopAgent {
                            scope: StopScope::Agent {
                                agent_id: this.state.selected_agent_id.clone(),
                            },
                        });
                        cx.notify();
                    })),
                )
            })
            .child(
                nv_button(
                    "chat-console-toggle",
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
                    "chat-inspector-toggle",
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

        let msg_count = self
            .state
            .conversation
            .as_ref()
            .map(|c| c.messages.len())
            .unwrap_or(0);
        let queue = self
            .state
            .conversation
            .as_ref()
            .map(|c| c.queue.clone())
            .unwrap_or_default();

        let has_stream = is_busy
            || !self.state.streaming_draft.is_empty()
            || !self.state.streaming_thinking.is_empty();
        let has_more = self.state.chat_has_more;

        let body_area: AnyElement = if msg_count == 0 && !has_stream {
            let name = active_agent
                .as_ref()
                .map(|a| a.agent.name.clone())
                .unwrap_or_else(|| "Crew".into());
            let sub = if is_channel {
                "Coordinate multiple crew members in one shared room."
            } else {
                active_agent
                    .as_ref()
                    .map(|a| a.agent.title.as_str())
                    .unwrap_or("Local-first specialist")
            };

            let starters = [
                (CrewId::Nomi, "Summarize workspace", "Summarize what we can build together."),
                (CrewId::Koda, "Draft an HTTP tool", "Draft a clean declarative HTTP tool."),
                (CrewId::Kala, "Check routines", "Suggest a quiet health check routine."),
            ];
            let mut chips = div()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap(px(8.0))
                .pt(px(8.0));
            for (i, (c, label, prompt)) in starters.into_iter().enumerate() {
                let p_own = prompt.to_owned();
                chips = chips.child(
                    nv_starter_chip(SharedString::from(format!("cs-{i}")), c, label, &t)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.send_chat_message(p_own.clone());
                            cx.notify();
                        })),
                );
            }

            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .px(px(28.0))
                .py(px(40.0))
                .gap(px(12.0))
                .child(nv_agent_shape(active_shape, active_tone, 48.0, true))
                .child(
                    div()
                        .text_size(px(22.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.text)
                        .child(name),
                )
                .child(
                    div()
                        .text_size(px(TEXT_BODY))
                        .text_color(t.text_2)
                        .text_center()
                        .child(sub.to_owned()),
                )
                .child(chips)
                .into_any_element()
        } else {
            let item_count = usize::from(has_more) + msg_count + usize::from(has_stream);
            let conv_key = format!(
                "{:?}:{}:{:?}",
                self.state.active_page,
                self.state.active_conversation_id(),
                self.state.selected_thread_id
            );
            if self.last_chat_key != conv_key || self.chat_list.item_count() != item_count {
                self.last_chat_key = conv_key;
                self.chat_list.reset(item_count);
            }

            let view = cx.entity().clone();
            let list_el = list(self.chat_list.clone(), move |ix, window, cx| {
                view.update(cx, |this, cx| this.render_chat_list_item(ix, window, cx))
            })
            .size_full();

            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .w_full()
                .relative()
                .child(list_el)
                .vertical_scrollbar(&self.chat_list)
                .into_any_element()
        };

        let mut header_slot_items: Vec<AnyElement> = Vec::new();
        if !queue.is_empty() {
            header_slot_items.push(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pb(px(6.0))
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .text_size(px(TEXT_META))
                            .text_color(t.text_2)
                            .child(format!("{} queued message(s)", queue.len())),
                    )
                    .child(
                        nv_button(
                            "clear-q",
                            "Clear",
                            NvButtonVariant::Ghost,
                            NvButtonSize::Sm,
                            None,
                            None,
                            &t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let _ = this.state.dispatch(Command::QueueControl {
                                agent_id: this.state.selected_agent_id.clone(),
                                item_id: None,
                                action: QueueAction::ClearAll,
                            });
                            cx.notify();
                        })),
                    )
                    .into_any_element(),
            );
        }
        if let Some(att_strip) = self.render_attachments_strip(cx) {
            header_slot_items.push(att_strip);
        }

        let header_slot = if header_slot_items.is_empty() {
            None
        } else {
            let mut wrap = div().flex().flex_col().gap(px(6.0));
            for el in header_slot_items {
                wrap = wrap.child(el);
            }
            Some(wrap.into_any_element())
        };

        let (tb_left, tb_right) = self.render_composer_toolbars("Send", cx);
        let composer = nv_prompt_composer(
            is_busy || !self.state.streaming_draft.is_empty(),
            header_slot,
            Input::new(&self.composer).appearance(false).into_any_element(),
            tb_left,
            tb_right,
            false,
            &t,
        );

        let composer_wrap = if is_busy {
            let glow_color = t.accent_soft;
            let aura_bg = div()
                .absolute()
                .inset(px(-3.0))
                .rounded(px(18.0))
                .bg(linear_gradient(
                    115.0,
                    linear_color_stop(t.aura_1, 0.0),
                    linear_color_stop(t.accent_soft, 1.0),
                ))
                .shadow(vec![BoxShadow {
                    color: glow_color,
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: px(26.0),
                    spread_radius: px(3.0),
                }])
                .with_animation(
                    "chat-composer-aura",
                    Animation::new(Duration::from_millis(1800))
                        .repeat()
                        .with_easing(bounce(ease_in_out)),
                    |el, delta| el.opacity(0.28 + delta * 0.72),
                );
            div()
                .relative()
                .w_full()
                .max_w(px(760.0))
                .child(aura_bg)
                .child(div().relative().w_full().child(composer))
                .into_any_element()
        } else {
            div()
                .w_full()
                .max_w(px(760.0))
                .child(composer)
                .into_any_element()
        };

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(nv_top_bar(header_leading, header_trailing, true, &t))
            .when(is_busy, |d| {
                d.child(
                    div()
                        .w_full()
                        .h(px(3.0))
                        .flex_shrink_0()
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(t.aura_1, 0.0),
                            linear_color_stop(t.accent, 1.0),
                        ))
                        .with_animation(
                            "chat-working-aura-bar",
                            Animation::new(Duration::from_millis(1500))
                                .repeat()
                                .with_easing(bounce(ease_in_out)),
                            |el, delta| el.opacity(0.28 + delta * 0.72),
                        ),
                )
            })
            .child(body_area)
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .flex()
                    .justify_center()
                    .px(px(20.0))
                    .pt(px(8.0))
                    .pb(px(14.0))
                    .child(composer_wrap),
            )
    }

    fn render_chat_list_item(
        &self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let is_channel = self.state.active_page == NavPage::Channels;
        let agent_phase = self
            .state
            .selected_agent()
            .map(|a| a.phase)
            .unwrap_or(AgentPhase::Idle);
        let is_busy = !is_channel && agent_phase != AgentPhase::Idle;
        let has_more = self.state.chat_has_more;
        let has_stream = is_busy
            || !self.state.streaming_draft.is_empty()
            || !self.state.streaming_thinking.is_empty();
        let offset = usize::from(has_more);
        let msg_count = self
            .state
            .conversation
            .as_ref()
            .map(|c| c.messages.len())
            .unwrap_or(0);

        let content: AnyElement = if has_more && ix == 0 {
            div()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    nv_button(
                        "chat-load-more",
                        "Load earlier messages",
                        NvButtonVariant::Secondary,
                        NvButtonSize::Sm,
                        None,
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.load_more_chat_messages();
                        cx.notify();
                    })),
                )
                .into_any_element()
        } else if ix >= offset && ix < offset + msg_count {
            let msg = self
                .state
                .conversation
                .as_ref()
                .and_then(|c| c.messages.get(ix - offset))
                .cloned();
            if let Some(m) = msg {
                self.render_chat_message_item(m, &t, window, cx)
            } else {
                div().into_any_element()
            }
        } else if has_stream {
            let active_agent = self.state.selected_agent();
            let active_crew = self.state.selected_crew_id();
            let mut bodies: Vec<AnyElement> = Vec::new();
            if !self.state.streaming_thinking.is_empty() {
                bodies.push(
                    div()
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(R_MD))
                        .bg(t.surface_2)
                        .border_1()
                        .border_color(t.border)
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .child(Spinner::new().small().color(t.accent_text))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(TEXT_META))
                                .line_height(relative(1.45))
                                .text_color(t.text_2)
                                .child(self.state.streaming_thinking.clone()),
                        )
                        .into_any_element(),
                );
            } else if is_busy && self.state.streaming_draft.is_empty() {
                bodies.push(
                    div()
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(R_MD))
                        .bg(t.surface_2)
                        .border_1()
                        .border_color(t.border)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(Spinner::new().small().color(t.accent_text))
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .text_color(t.text_2)
                                .child(format!("{}…", phase_label(agent_phase))),
                        )
                        .into_any_element(),
                );
            }
            if !self.state.streaming_draft.is_empty() {
                bodies.push(
                    TextView::markdown(
                        "md-stream-live",
                        self.state.streaming_draft.clone(),
                        window,
                        cx,
                    )
                    .selectable(true)
                    .into_any_element(),
                );
            }
            nv_crew_turn(
                active_crew,
                active_agent
                    .map(|a| a.agent.name.clone())
                    .unwrap_or_else(|| "Nomi".into()),
                Some(active_crew.role_hint()),
                Some("Working…".into()),
                bodies,
                None,
                None,
                &t,
            )
            .into_any_element()
        } else {
            div().into_any_element()
        };

        div()
            .w_full()
            .flex()
            .justify_center()
            .px(px(28.0))
            .pt(if ix == 0 { px(24.0) } else { px(0.0) })
            .pb(px(20.0))
            .child(div().w_full().max_w(px(704.0)).child(content))
            .into_any_element()
    }

    fn render_chat_message_item(
        &self,
        msg: MessageView,
        t: &NomiTokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if msg.role == MessageRole::User {
            return nv_user_turn(msg.text, &[], None, t).into_any_element();
        }
        let msg_crew = CrewId::from_agent(&msg.sender_name, &msg.sender_name);
        let mut bodies: Vec<AnyElement> = Vec::new();
        let msg_id_for_actions = msg.id.clone();
        let copy_text = msg.text.clone();

        if !msg.text.trim().is_empty() {
            bodies.push(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(TEXT_BODY))
                    .line_height(relative(1.55))
                    .text_color(t.text)
                    .child(
                        TextView::markdown(
                            SharedString::from(format!("md-{}", msg.id)),
                            msg.text.clone(),
                            window,
                            cx,
                        )
                        .selectable(true),
                    )
                    .into_any_element(),
            );
        }

        for (bi, block) in msg.blocks.into_iter().enumerate() {
            match block {
                ContentBlock::Reasoning { text } => {
                    let key = format!("{}-r-{bi}", msg.id);
                    let open = self.state.expanded_reasoning.contains(&key);
                    let key_click = key.clone();
                    let steps = vec![ThinkingStepView {
                        kind: ThinkingStepKind::Think,
                        tool: "Thought".into(),
                        target: None,
                        detail: Some(text),
                        duration: None,
                        added: None,
                        removed: None,
                        chips: vec![],
                        is_done: true,
                        is_error: false,
                    }];
                    let (trigger, panel) = nv_thinking_timeline(
                        SharedString::from(format!("tl-{key}")),
                        "Reasoning",
                        &steps,
                        open,
                        false,
                        t,
                    );
                    bodies.push(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(trigger.on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.state.toggle_reasoning(key_click.clone());
                                    cx.notify();
                                },
                            )))
                            .when_some(panel, |d, p| d.child(p))
                            .into_any_element(),
                    );
                }
                ContentBlock::ToolCall {
                    call_id,
                    name,
                    output,
                    is_error,
                    ..
                } => {
                    let open = self.state.expanded_shell_outputs.contains(&call_id);
                    let cid_click = call_id.clone();
                    bodies.push(
                        div()
                            .id(SharedString::from(format!("tc-wrap-{call_id}")))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.toggle_shell_output(cid_click.clone());
                                cx.notify();
                            }))
                            .child(nv_shell_output_card(
                                SharedString::from(format!("tc-{call_id}")),
                                name,
                                output,
                                is_error,
                                open,
                                t,
                            ))
                            .into_any_element(),
                    );
                }
                ContentBlock::SubagentCard {
                    subagent_id,
                    title,
                    status,
                    steps,
                    summary,
                    ..
                } => {
                    let open = self.state.expanded_reasoning.contains(&subagent_id);
                    let sid_click = subagent_id.clone();
                    let step_views: Vec<ThinkingStepView> = steps
                        .into_iter()
                        .map(|s| ThinkingStepView {
                            kind: match s.kind {
                                nomibot_core::SubagentStepKind::Read => ThinkingStepKind::Read,
                                nomibot_core::SubagentStepKind::Edit => ThinkingStepKind::Edit,
                                nomibot_core::SubagentStepKind::Command => ThinkingStepKind::Run,
                                nomibot_core::SubagentStepKind::Search
                                | nomibot_core::SubagentStepKind::Web => ThinkingStepKind::Search,
                                _ => ThinkingStepKind::Think,
                            },
                            tool: s.text,
                            target: None,
                            detail: None,
                            duration: None,
                            added: None,
                            removed: None,
                            chips: vec![],
                            is_done: status == SubagentStatus::Completed,
                            is_error: status == SubagentStatus::Failed,
                        })
                        .collect();
                    let (trig, panel) = nv_thinking_timeline(
                        SharedString::from(format!("sa-{subagent_id}")),
                        format!("{title} · {}", subagent_status_label(status)),
                        &step_views,
                        open,
                        status == SubagentStatus::Running,
                        t,
                    );
                    bodies.push(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(trig.on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.state.toggle_reasoning(sid_click.clone());
                                    cx.notify();
                                },
                            )))
                            .when_some(panel, |d, p| d.child(p))
                            .when_some(summary, |d, sum| {
                                d.child(
                                    div()
                                        .text_size(px(TEXT_META))
                                        .text_color(t.text_2)
                                        .child(sum),
                                )
                            })
                            .into_any_element(),
                    );
                }
                ContentBlock::Approval {
                    request_id,
                    tool_name,
                    summary,
                    status,
                    ..
                } => {
                    let tone = match status {
                        ApprovalStatus::Pending => NvBadgeTone::Warn,
                        ApprovalStatus::Accepted => NvBadgeTone::Accent,
                        ApprovalStatus::Declined => NvBadgeTone::Danger,
                        ApprovalStatus::Expired => NvBadgeTone::Neutral,
                    };
                    let fields = vec![
                        ("Action".into(), tool_name.clone()),
                        ("Details".into(), summary),
                    ];
                    let footer = if status == ApprovalStatus::Pending {
                        let rid_a = request_id.clone();
                        let rid_d = request_id.clone();
                        Some(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    nv_button(
                                        SharedString::from(format!("dec-{rid_d}")),
                                        "Decline",
                                        NvButtonVariant::Secondary,
                                        NvButtonSize::Sm,
                                        Some(IconName::Close),
                                        None,
                                        t,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let _ = this.state.dispatch(Command::ResolveApproval {
                                            request_id: rid_d.clone(),
                                            decision: ApprovalDecision::Decline,
                                        });
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    nv_button(
                                        SharedString::from(format!("acc-{rid_a}")),
                                        "Approve",
                                        NvButtonVariant::Primary,
                                        NvButtonSize::Sm,
                                        Some(IconName::Check),
                                        None,
                                        t,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let _ = this.state.dispatch(Command::ResolveApproval {
                                            request_id: rid_a.clone(),
                                            decision: ApprovalDecision::Accept,
                                        });
                                        cx.notify();
                                    })),
                                )
                                .into_any_element(),
                        )
                    } else {
                        None
                    };
                    bodies.push(
                        nv_approval_card(
                            msg_crew,
                            format!("Approve {tool_name}"),
                            "Needs your confirmation",
                            approval_status_label(status),
                            tone,
                            &fields,
                            false,
                            footer,
                            t,
                        )
                        .into_any_element(),
                    );
                }
                ContentBlock::AskUser {
                    request_id,
                    questions,
                    answered,
                } => {
                    for q in questions {
                        let qid = q.id.clone();
                        let mut opts = div().flex().flex_wrap().gap(px(6.0));
                        for (oi, opt) in q.options.into_iter().enumerate() {
                            let rid = request_id.clone();
                            let qid_in = qid.clone();
                            let opt_val = opt.clone();
                            opts = opts.child(
                                nv_choice_chip(
                                    SharedString::from(format!("ask-{rid}-{qid}-{oi}")),
                                    opt,
                                    None,
                                    false,
                                    t,
                                )
                                .when(!answered, |el| {
                                    el.on_click(cx.listener(move |this, _, _, cx| {
                                        let mut answers = HashMap::new();
                                        answers.insert(qid_in.clone(), vec![opt_val.clone()]);
                                        let _ = this.state.dispatch(Command::AnswerPrompt {
                                            request_id: rid.clone(),
                                            answers,
                                        });
                                        cx.notify();
                                    }))
                                }),
                            );
                        }
                        bodies.push(
                            nv_clarify_card(
                                msg_crew,
                                q.question,
                                q.detail.map(SharedString::from),
                                answered,
                                opts.into_any_element(),
                                t,
                            )
                            .into_any_element(),
                        );
                    }
                }
                ContentBlock::Todos { items } => {
                    let views: Vec<TodoItemView> = items
                        .into_iter()
                        .map(|i| TodoItemView {
                            text: i.title,
                            state: match i.status {
                                TodoStatus::Done => TodoItemState::Done,
                                TodoStatus::InProgress => TodoItemState::Running,
                                _ => TodoItemState::Waiting,
                            },
                        })
                        .collect();
                    bodies.push(nv_todo_card(msg_crew, "Tasks", &views, t).into_any_element());
                }
                ContentBlock::Plan {
                    version,
                    title,
                    markdown,
                } => {
                    let steps: Vec<PlanStepView> = markdown
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .take(6)
                        .map(|l| PlanStepView {
                            label: l.trim_start_matches(['-', '*', ' ']).to_owned(),
                            state: TodoItemState::Waiting,
                            owner: Some(msg_crew),
                            added: false,
                        })
                        .collect();
                    bodies.push(
                        nv_plan_run_card(title, version, PlanRunState::Proposed, &steps, None, t)
                            .into_any_element(),
                    );
                }
                ContentBlock::Table {
                    title,
                    columns,
                    rows,
                    truncated,
                } => {
                    let formatted_rows: Vec<Vec<String>> = rows
                        .into_iter()
                        .map(|r| {
                            columns
                                .iter()
                                .map(|c| {
                                    r.get(c)
                                        .map(|v| v.to_string().trim_matches('"').to_owned())
                                        .unwrap_or_default()
                                })
                                .collect()
                        })
                        .collect();
                    bodies.push(
                        nv_data_table_card(
                            title.unwrap_or_else(|| "Results".into()),
                            &columns,
                            &formatted_rows,
                            truncated,
                            t,
                        )
                        .into_any_element(),
                    );
                }
                ContentBlock::Stopped { reason, tasks } => {
                    let body_text = if tasks.is_empty() {
                        reason
                    } else {
                        format!("{reason} · {} task(s) paused", tasks.len())
                    };
                    bodies.push(
                        nv_run_state_banner(NvRunStateKind::Stopped, "Paused", body_text, None, t)
                            .into_any_element(),
                    );
                }
                ContentBlock::FileArtifact {
                    path,
                    label,
                    mime_type,
                } => {
                    let art_key = format!("{}-art-{bi}", msg.id);
                    let tab = self
                        .state
                        .artifact_tabs
                        .get(&art_key)
                        .copied()
                        .unwrap_or(ArtifactViewTab::Preview);
                    let k_prev = art_key.clone();
                    let k_code = art_key.clone();
                    let tabs = div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            nv_button(
                                SharedString::from(format!("ap-{art_key}")),
                                "Preview",
                                if tab == ArtifactViewTab::Preview {
                                    NvButtonVariant::Secondary
                                } else {
                                    NvButtonVariant::Ghost
                                },
                                NvButtonSize::Sm,
                                None,
                                None,
                                t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state
                                    .artifact_tabs
                                    .insert(k_prev.clone(), ArtifactViewTab::Preview);
                                cx.notify();
                            })),
                        )
                        .child(
                            nv_button(
                                SharedString::from(format!("ac-{art_key}")),
                                "Code",
                                if tab == ArtifactViewTab::Code {
                                    NvButtonVariant::Secondary
                                } else {
                                    NvButtonVariant::Ghost
                                },
                                NvButtonSize::Sm,
                                None,
                                None,
                                t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state
                                    .artifact_tabs
                                    .insert(k_code.clone(), ArtifactViewTab::Code);
                                cx.notify();
                            })),
                        )
                        .into_any_element();
                    bodies.push(
                        nv_artifact_preview_card(
                            label.clone(),
                            mime_type.unwrap_or_else(|| "Artifact".into()),
                            label,
                            path.clone(),
                            path,
                            tab,
                            tabs,
                            None,
                            t,
                        )
                        .into_any_element(),
                    );
                }
                ContentBlock::SkillSuggestion {
                    slug,
                    name,
                    description,
                    ..
                } => {
                    bodies.push(
                        nv_connect_action_card(
                            format!("Suggested skill: {name}"),
                            description,
                            &[&format!("${slug}")],
                            nv_button(
                                SharedString::from(format!("sk-save-{slug}")),
                                "View Skills",
                                NvButtonVariant::Primary,
                                NvButtonSize::Sm,
                                None,
                                None,
                                t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.active_page = NavPage::Plugins;
                                this.state.active_plugin_tab = crate::state::PluginTab::Skills;
                                this.state.refresh_all();
                                cx.notify();
                            }))
                            .into_any_element(),
                            t,
                        )
                        .into_any_element(),
                    );
                }
                _ => {}
            }
        }

        let fb = self.state.message_feedback.get(&msg_id_for_actions).copied();
        let id_up = msg_id_for_actions.clone();
        let id_dn = msg_id_for_actions.clone();
        let id_cp = msg_id_for_actions.clone();
        let actions = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                nv_button(
                    SharedString::from(format!("cp-{id_cp}")),
                    "",
                    NvButtonVariant::Ghost,
                    NvButtonSize::Sm,
                    Some(IconName::Copy),
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                    this.state.toast_message = Some("Copied reply".into());
                    cx.notify();
                })),
            )
            .child(
                nv_button(
                    SharedString::from(format!("up-{id_up}")),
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
                    this.state.set_message_feedback(id_up.clone(), true);
                    cx.notify();
                })),
            )
            .child(
                nv_button(
                    SharedString::from(format!("dn-{id_dn}")),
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
                    this.state.set_message_feedback(id_dn.clone(), false);
                    cx.notify();
                })),
            )
            .into_any_element();

        nv_crew_turn(
            msg_crew,
            msg.sender_name,
            Some(msg_crew.role_hint()),
            None,
            bodies,
            Some(actions),
            None,
            t,
        )
        .into_any_element()
    }
}
