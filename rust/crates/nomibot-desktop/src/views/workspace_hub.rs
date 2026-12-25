use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, IntoElement, SharedString, Window};
use gpui_component::IconName;

use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{
    nv_button, nv_card, NvButtonSize, NvButtonVariant, NvCardElevation,
    NvCardPadding,
};
use crate::ds::shells::nv_top_bar;
use crate::ds::tokens::{NomiTokens, R_PILL, TEXT_META};
use crate::state::{NavPage, WorkspaceHubTab};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_workspace_hub(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let active_tab = self.state.workspace_hub_tab;

        let tabs = [
            (WorkspaceHubTab::Account, "General"),
            (WorkspaceHubTab::Scout, "Scout & Routines"),
            (WorkspaceHubTab::Workflows, "Workflows"),
            (WorkspaceHubTab::Plugins, "Plugins Studio"),
            (WorkspaceHubTab::Host, "Remote Host"),
        ];

        let mut seg = nv_segmented_track(&t);
        for (tab, label) in tabs {
            seg = seg.child(
                nv_segmented_option(
                    SharedString::from(format!("hub-tab-{label}")),
                    label,
                    None,
                    active_tab == tab,
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.workspace_hub_tab = tab;
                    this.state.refresh_all();
                    cx.notify();
                })),
            );
        }

        let topbar = nv_top_bar(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child("Workspace & Account"),
                )
                .child(seg)
                .into_any_element(),
            nv_button(
                "hub-close",
                "Back to Chat",
                NvButtonVariant::Ghost,
                NvButtonSize::Sm,
                Some(IconName::Close),
                None,
                &t,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.active_page = NavPage::Chats;
                cx.notify();
            }))
            .into_any_element(),
            true,
            &t,
        );

        let content: AnyElement = match active_tab {
            WorkspaceHubTab::Account => self.render_workspace_hub_account(&t, cx),
            WorkspaceHubTab::Scout => self.render_scout_stage(cx).into_any_element(),
            WorkspaceHubTab::Workflows => self.render_workflows_stage(cx).into_any_element(),
            WorkspaceHubTab::Plugins => self.render_plugins_stage(cx).into_any_element(),
            WorkspaceHubTab::Host => self.render_host_stage(cx).into_any_element(),
        };

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(topbar)
            .child(div().flex_1().min_h_0().w_full().flex().child(content))
    }

    fn render_workspace_hub_account(
        &self,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let profile_card = if let Some(profile) = &self.state.profile.profile {
            nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .w(px(42.0))
                                .h(px(42.0))
                                .rounded(px(R_PILL))
                                .bg(t.surface_2)
                                .border_1()
                                .border_color(t.border_strong)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child(profile.initials()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child(profile.display_name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_META))
                                        .text_color(t.text_3)
                                        .child("Saved on this computer"),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            nv_button(
                                "hub-change-name",
                                "Change name",
                                NvButtonVariant::Secondary,
                                NvButtonSize::Sm,
                                None,
                                None,
                                t,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.change_name(window, cx);
                            })),
                        ),
                )
        } else {
            nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
                .w_full()
                .child(div().text_size(px(13.0)).text_color(t.text_2).child("Local workspace"))
        };

        let quick_actions = nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child("Setup"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(
                        nv_button(
                            "hub-open-agent-setup",
                            "Set Up Coding Agent",
                            NvButtonVariant::Primary,
                            NvButtonSize::Sm,
                            Some(IconName::Bot),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.reopen_agent_setup_screen();
                            cx.notify();
                        })),
                    )
                    .child(
                        nv_button(
                            "hub-open-permissions",
                            "Computer Use Permissions",
                            NvButtonVariant::Secondary,
                            NvButtonSize::Sm,
                            Some(IconName::Settings),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.reopen_permissions_screen();
                            cx.notify();
                        })),
                    ),
            );

        div()
            .flex_1()
            .w_full()
            .p(px(28.0))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(720.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(profile_card)
                    .child(quick_actions),
            )
            .into_any_element()
    }
}
