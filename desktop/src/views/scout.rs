use gpui::{div, prelude::*, px, Context, FontWeight, IntoElement, SharedString};
use gpui_component::scroll::ScrollableElement;
use gpui_component::switch::Switch;
use gpui_component::IconName;
use nomibot_core::{
    Command, FollowUpAction, RoutineSpec, RoutineTriggerKind, ScoutConfigPatch,
};

use crate::ds::blocks::{nv_inbox_row, nv_setting_row, nv_state_banner, NvStateKind};
use crate::ds::primitives::{
    nv_badge, nv_button, nv_card, NvBadgeTone, NvButtonSize, NvButtonVariant, NvCardElevation,
    NvCardPadding,
};
use crate::ds::shells::nv_top_bar;
use crate::ds::tokens::{CrewId, NomiTokens, TEXT_CONTROL, TEXT_META};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_scout_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let dash = self.state.scout.clone();
        let cfg = dash.as_ref().map(|d| d.config.clone()).unwrap_or_default();
        let today = dash.as_ref().map(|d| d.today.clone()).unwrap_or_default();
        let routines = dash.as_ref().map(|d| d.routines.clone()).unwrap_or_default();

        let topbar = nv_top_bar(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child("Scout")
                .into_any_element(),
            nv_button(
                "scout-add-routine",
                "Add Health Check",
                NvButtonVariant::Primary,
                NvButtonSize::Sm,
                Some(IconName::Plus),
                None,
                &t,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                let _ = this.state.dispatch(Command::UpsertRoutine {
                    routine: RoutineSpec {
                        id: uuid::Uuid::new_v4().to_string(),
                        agent_id: this.state.selected_agent_id.clone(),
                        name: "Workspace Health Check".into(),
                        prompt: "Summarize any workspace changes.".into(),
                        trigger_kind: RoutineTriggerKind::Interval,
                        schedule: "1h".into(),
                        check_script: Some("echo 'ok'".into()),
                        quiet_run: true,
                        enabled: true,
                        flow_targets: vec![],
                        last_run_at_ms: None,
                        last_status: None,
                    },
                });
                this.state.toast_message = Some("Added Workspace Health Check routine".into());
                cx.notify();
            }))
            .into_any_element(),
            true,
            &t,
        );

        let settings_card = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t)
            .child(nv_setting_row(
                "Proactivity",
                Some("Surface quiet reminders and follow-ups from your crew conversations.".into()),
                Switch::new("sc-enabled")
                    .checked(cfg.enabled)
                    .on_click(cx.listener(|this, checked, _, cx| {
                        let _ = this.state.dispatch(Command::UpdateScoutConfig {
                            patch: ScoutConfigPatch {
                                enabled: Some(*checked),
                                ..Default::default()
                            },
                        });
                        cx.notify();
                    }))
                    .into_any_element(),
                false,
                &t,
            ))
            .child(nv_setting_row(
                "Deadlines",
                Some("Track upcoming due dates and promised deliverables.".into()),
                Switch::new("sc-deadlines")
                    .checked(cfg.topic_deadlines)
                    .on_click(cx.listener(|this, checked, _, cx| {
                        let _ = this.state.dispatch(Command::UpdateScoutConfig {
                            patch: ScoutConfigPatch {
                                topic_deadlines: Some(*checked),
                                ..Default::default()
                            },
                        });
                        cx.notify();
                    }))
                    .into_any_element(),
                false,
                &t,
            ))
            .child(nv_setting_row(
                "Ideas & improvements",
                Some("Capture useful follow-up ideas without interrupting active work.".into()),
                Switch::new("sc-ideas")
                    .checked(cfg.topic_ideas)
                    .on_click(cx.listener(|this, checked, _, cx| {
                        let _ = this.state.dispatch(Command::UpdateScoutConfig {
                            patch: ScoutConfigPatch {
                                topic_ideas: Some(*checked),
                                ..Default::default()
                            },
                        });
                        cx.notify();
                    }))
                    .into_any_element(),
                true,
                &t,
            ));

        let mut body = div()
            .w_full()
            .max_w(px(860.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(settings_card)
            .child(
                div()
                    .text_size(px(TEXT_META))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_3)
                    .child("Today's follow-ups"),
            );

        if today.is_empty() {
            body = body.child(nv_state_banner(
                NvStateKind::Empty,
                "You're all caught up",
                Some("Mention deadlines or next steps in chat and Scout will track them here.".into()),
                None,
                &t,
            ));
        } else {
            let mut list_card = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t).overflow_hidden();
            for item in today {
                let id_done = item.id.clone();
                let (row, check_btn) = nv_inbox_row(
                    SharedString::from(format!("fu-ck-{id_done}")),
                    item.title,
                    item.detail,
                    "Today",
                    CrewId::Kala,
                    false,
                    Some(
                        nv_button(
                            SharedString::from(format!("fu-btn-{id_done}")),
                            "Done",
                            NvButtonVariant::Secondary,
                            NvButtonSize::Sm,
                            None,
                            None,
                            &t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let _ = this.state.dispatch(Command::ActOnFollowUp {
                                item_id: id_done.clone(),
                                action: FollowUpAction::Complete,
                            });
                            cx.notify();
                        }))
                        .into_any_element(),
                    ),
                    &t,
                );
                list_card = list_card.child(
                    div()
                        .flex()
                        .items_center()
                        .pl(px(16.0))
                        .child(check_btn)
                        .child(row),
                );
            }
            body = body.child(list_card);
        }

        body = body.child(
            div()
                .text_size(px(TEXT_META))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_3)
                .child("Routines"),
        );

        if routines.is_empty() {
            body = body.child(nv_state_banner(
                NvStateKind::Empty,
                "No routines yet",
                Some("Create a quiet check-script routine to monitor workspaces on a schedule.".into()),
                None,
                &t,
            ));
        } else {
            let mut r_card = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t).overflow_hidden();
            let last_idx = routines.len().saturating_sub(1);
            for (idx, r) in routines.into_iter().enumerate() {
                let rid = r.id.clone();
                r_card = r_card.child(nv_setting_row(
                    r.name,
                    Some(r.prompt.into()),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(nv_badge(r.schedule, NvBadgeTone::Neutral, false, &t))
                        .child(
                            nv_button(
                                SharedString::from(format!("run-r-{rid}")),
                                "Run now",
                                NvButtonVariant::Secondary,
                                NvButtonSize::Sm,
                                None,
                                None,
                                &t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let _ = this.state.dispatch(Command::RunRoutineNow {
                                    routine_id: rid.clone(),
                                    payload: None,
                                });
                                this.state.toast_message = Some("Routine triggered".into());
                                cx.notify();
                            })),
                        )
                        .into_any_element(),
                    idx == last_idx,
                    &t,
                ));
            }
            body = body.child(r_card);
        }

        let _ = TEXT_CONTROL;

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(topbar)
            .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(body))
    }
}
