use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, Context, Div, FontWeight,
    IntoElement, SharedString,
};
use gpui_component::{Icon, IconName};
use nomibot_core::DecisionKind;

use super::organization::{actions, button, list_card, section};
use crate::ds::blocks::{
    nv_mascot, nv_setting_row, nv_state_banner, NvStateKind,
};
use crate::ds::primitives::{nv_button, NvButtonSize, NvButtonVariant};
use crate::ds::shells::{nv_scroll_y, nv_top_bar};
use crate::ds::tokens::{CrewId, NomiTokens, R_PILL, TEXT_META};
use crate::home::{HomePlan, HomeWorkflow};
use crate::organization::{ago, artifact_kind_label};
use crate::state::NavPage;
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_home_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);

        let content = div()
            .w_full()
            .max_w(px(760.0))
            .mx_auto()
            .px(px(28.0))
            .pt(px(40.0))
            .pb(px(40.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(20.0))
            .child(nv_mascot(CrewId::Nomi, 56.0))
            .child(
                div()
                    .text_size(px(28.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child("What do you need done?"),
            )
            .child(self.start_box(&t, cx))
            .child(self.home_question(&t, cx))
            .child(self.home_work(&t, cx));

        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(280.0))
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(t.aura_wash, 0.0),
                        linear_color_stop(gpui::rgba(0x00000000), 1.0),
                    )),
            )
            .child(nv_top_bar(
                div().into_any_element(),
                self.home_actions(&t, cx),
                false,
                &t,
            ))
            .child(nv_scroll_y("home-scroll", &self.home_scroll, content))
    }

    /// The box above makes something. A question goes to the crew instead.
    fn home_question(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        div()
            .debug_selector(|| "home-question".into())
            .flex_shrink_0()
            .child(
                button(
                    "home-question",
                    "Just a question? Ask your crew",
                    NvButtonVariant::Ghost,
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.state.go_to(NavPage::Chats);
                    this.composer
                        .update(cx, |input, cx| input.focus(window, cx));
                    cx.notify();
                })),
            )
    }

    fn home_actions(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let crew = self.state.overview.as_ref().map_or(0, |o| o.agents.len());
        let shortcut = if cfg!(target_os = "macos") {
            "⌘K"
        } else {
            "Ctrl K"
        };
        actions()
            .child(
                div()
                    .id("home-search-pill")
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded(px(R_PILL))
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.border)
                    .hover(|s| s.bg(t.surface_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_command_palette(window, cx);
                    }))
                    .child(
                        Icon::new(IconName::Search)
                            .size(px(13.0))
                            .text_color(t.text_3),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_META))
                            .text_color(t.text_2)
                            .child("Search"),
                    )
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .bg(t.surface_2)
                            .text_size(px(10.5))
                            .text_color(t.text_3)
                            .child(shortcut),
                    ),
            )
            .child(
                nv_button(
                    "home-crew",
                    format!("My crew {crew}"),
                    NvButtonVariant::Secondary,
                    NvButtonSize::Sm,
                    Some(IconName::Bot),
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.go_to(NavPage::Chats);
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    fn home_work(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let home = &self.state.home;
        let mut page = div()
            .w_full()
            .flex_shrink_0()
            .pt(px(20.0))
            .flex()
            .flex_col()
            .gap(px(12.0));

        if let Some(error) = home.error.clone() {
            page = page.child(nv_state_banner(
                NvStateKind::Error,
                "Your work could not load",
                Some(error.into()),
                Some(
                    button(
                        "home-retry",
                        "Try again",
                        NvButtonVariant::Secondary,
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.refresh_home();
                        cx.notify();
                    }))
                    .into_any_element(),
                ),
                t,
            ));
        } else if home.is_empty() {
            return page.child(nv_state_banner(
                NvStateKind::Empty,
                "Nothing in progress",
                Some("Work you start shows up here, along with anything that needs your approval.".into()),
                Some(
                    button("home-projects", "Go to Studio", NvButtonVariant::Secondary, None, t)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.go_to(NavPage::Organization);
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
                t,
            ));
        }

        let waiting = home.decisions.len() + home.chats.len() + home.workflows.len();
        if waiting > 0 {
            let mut card = list_card(t);
            for (index, flow) in home.workflows.iter().enumerate() {
                let about = "Asks before its last step · started";
                card = card.child(self.workflow_row(flow, about, index + 1 == waiting, t, cx));
            }
            let waiting = waiting - home.workflows.len();
            for (index, item) in home.decisions.iter().enumerate() {
                card = card.child(self.decision_row(item, index, index + 1 == waiting, t, cx));
            }
            for (index, chat) in home.chats.iter().enumerate() {
                let who = self
                    .state
                    .overview
                    .iter()
                    .flat_map(|o| &o.agents)
                    .find(|a| a.agent.id == chat.agent_id)
                    .map_or("Your crew", |a| a.agent.name.as_str());
                let target = chat.clone();
                card = card.child(nv_setting_row(
                    chat.summary.clone(),
                    Some(format!("{who} asked in chat · {}", ago(chat.requested_at_ms)).into()),
                    button(
                        SharedString::from(format!("home-chat-{index}")),
                        "Open chat",
                        NvButtonVariant::Primary,
                        None,
                        t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.show_chat(&target);
                        cx.notify();
                    }))
                    .into_any_element(),
                    home.decisions.len() + index + 1 == waiting,
                    t,
                ));
            }
            page = page.child(section("Waiting for you", t)).child(card);
        }

        if !home.missed.is_empty() {
            let mut card = list_card(t);
            for (index, flow) in home.missed.iter().enumerate() {
                let last = index + 1 == home.missed.len();
                card = card.child(self.workflow_row(flow, "Did not finish · started", last, t, cx));
            }
            page = page.child(section("Scheduled workflows", t)).child(card);
        }

        for (label, plans) in [
            ("Needs attention", &home.failed),
            ("In progress", &home.running),
            ("Recently finished", &home.finished),
        ] {
            if !plans.is_empty() {
                page = page
                    .child(section(label, t))
                    .child(self.home_plans(plans, t, cx));
            }
        }

        // A file waiting for approval is already listed above.
        let files: Vec<_> = home
            .files
            .iter()
            .filter(|file| {
                !home.decisions.iter().any(|d| {
                    matches!(&d.decision.kind, DecisionKind::Artifact { artifact_id, .. }
                        if artifact_id == &file.item.id)
                })
            })
            .collect();
        if !files.is_empty() {
            let mut card = list_card(t);
            let last = files.len() - 1;
            for (index, file) in files.into_iter().enumerate() {
                let (organization_id, id) = (file.organization_id.clone(), file.item.id.clone());
                card = card.child(nv_setting_row(
                    file.item.title.clone(),
                    Some(
                        format!(
                            "{} · {} · {}",
                            artifact_kind_label(file.item.kind),
                            file.project,
                            ago(file.item.updated_at_ms)
                        )
                        .into(),
                    ),
                    button(
                        SharedString::from(format!("home-file-{id}")),
                        "View",
                        NvButtonVariant::Secondary,
                        None,
                        t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.show_file(&organization_id, &id);
                        cx.notify();
                    }))
                    .into_any_element(),
                    index == last,
                    t,
                ));
            }
            page = page.child(section("Recent files", t)).child(card);
        }
        page
    }

    fn workflow_row(
        &self,
        flow: &HomeWorkflow,
        about: &str,
        last: bool,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = flow.id.clone();
        nv_setting_row(
            flow.name.clone(),
            Some(format!("{about} {}", ago(flow.started_at_ms).to_lowercase()).into()),
            button(
                SharedString::from(format!("home-flow-{id}")),
                "Open workflow",
                NvButtonVariant::Secondary,
                None,
                t,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.show_workflow(&id);
                cx.notify();
            }))
            .into_any_element(),
            last,
            t,
        )
    }

    fn home_plans(&self, plans: &[HomePlan], t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let mut card = list_card(t);
        for (index, plan) in plans.iter().enumerate() {
            let target = plan.clone();
            card = card.child(nv_setting_row(
                plan.title.clone(),
                Some(format!("{} · {}", plan.project, ago(plan.updated_at_ms)).into()),
                button(
                    SharedString::from(format!("home-plan-{}", plan.id)),
                    "Open",
                    NvButtonVariant::Secondary,
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state
                        .show_plan(&target.organization_id, &target.project_id, &target.id);
                    cx.notify();
                }))
                .into_any_element(),
                index + 1 == plans.len(),
                t,
            ));
        }
        card
    }
}
