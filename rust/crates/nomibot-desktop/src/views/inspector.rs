use gpui::{
    div, prelude::*, px, relative, AnyElement, ClipboardItem, Context, FontWeight, SharedString,
};
use gpui_component::IconName;
use nomibot_core::{AcpFlavor, AgentRuntimeKind, PermissionLevel};

use crate::ds::blocks::nv_agent_shape;
use crate::ds::primitives::{
    nv_badge, nv_button, nv_card, nv_choice_chip, NvBadgeTone, NvButtonSize, NvButtonVariant,
    NvCardElevation, NvCardPadding,
};
use crate::ds::shells::{nv_scroll_y_stretch, nv_top_bar};
use crate::ds::tokens::{
    permission_label, phase_label, runtime_label, NomiTokens, R_PILL, TEXT_META,
};
use crate::state::permission_hint;
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let agent = self.state.selected_agent().cloned();
        let (shape, tone) = self.state.selected_agent_look();
        let addr_url = format!("http://{}", self.state.gateway_addr);
        let addr_copy = addr_url.clone();
        let auth_copy = self.state.auth.copy();

        let topbar = nv_top_bar(
            div()
                .text_size(px(TEXT_META))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_2)
                .child("Inspector")
                .into_any_element(),
            nv_button(
                "insp-close",
                "",
                NvButtonVariant::Ghost,
                NvButtonSize::Sm,
                Some(IconName::Close),
                None,
                &t,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.inspector_open = false;
                cx.notify();
            }))
            .into_any_element(),
            true,
            &t,
        );

        let mut body = div()
            .w_full()
            .flex_shrink_0()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(16.0));
        if let Some(session) = self.state.auth.session.clone() {
            body = body.child(
                nv_card(NvCardElevation::Flat, NvCardPadding::Sm, &t)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(32.0))
                                    .h(px(32.0))
                                    .flex_shrink_0()
                                    .rounded(px(R_PILL))
                                    .bg(t.surface_2)
                                    .border_1()
                                    .border_color(t.border_strong)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child(session.initials),
                                    ),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .truncate()
                                            .child(session.display_name),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_3)
                                            .truncate()
                                            .child(session.email),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(nv_badge(
                                auth_copy.provider_label(session.provider),
                                NvBadgeTone::Neutral,
                                false,
                                &t,
                            ))
                            .child(
                                nv_button(
                                    "insp-sign-out",
                                    "Sign out",
                                    NvButtonVariant::Ghost,
                                    NvButtonSize::Sm,
                                    None,
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.sign_out(window, cx);
                                })),
                            ),
                    ),
            );
        }
        if let Some(a) = agent {
            let rt = runtime_label(a.agent.runtime_kind, a.agent.acp_flavor);

            body = body
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(nv_agent_shape(shape, tone, 38.0, true))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .truncate()
                                        .child(a.agent.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_META))
                                        .text_color(t.text_3)
                                        .truncate()
                                        .child(a.agent.title.clone()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(nv_badge(phase_label(a.phase), NvBadgeTone::Accent, true, &t))
                        .child(nv_badge(rt, NvBadgeTone::Neutral, false, &t)),
                )
                .child(
                    nv_card(NvCardElevation::Flat, NvCardPadding::Sm, &t)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(kv_line("Model", a.agent.model_id.clone(), &t))
                        .child(kv_line(
                            "Memory",
                            if a.agent.uses_memory { "Enabled" } else { "Off" },
                            &t,
                        ))
                        .child(kv_line(
                            "Tools",
                            a.agent.enabled_tools.len().to_string(),
                            &t,
                        )),
                )
                .child({
                    let agent_id = a.agent.id.clone();
                    let has_project = self.state.project_folder_name().is_some();
                    nv_card(NvCardElevation::Flat, NvCardPadding::Sm, &t)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(section_title("Project folder", &t))
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .line_height(relative(1.5))
                                .text_color(t.text_2)
                                .child(if has_project {
                                    a.agent.workspace_dir.clone()
                                } else {
                                    "Not set. This crew member works in its own folder.".into()
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(6.0))
                                .child(
                                    nv_button(
                                        "insp-folder-choose",
                                        if has_project { "Change folder" } else { "Choose folder" },
                                        NvButtonVariant::Secondary,
                                        NvButtonSize::Sm,
                                        Some(IconName::Folder),
                                        None,
                                        &t,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pick_project_folder(cx);
                                    })),
                                )
                                .when(has_project, |row| {
                                    row.child(
                                        nv_button(
                                            "insp-folder-clear",
                                            "Stop using it",
                                            NvButtonVariant::Ghost,
                                            NvButtonSize::Sm,
                                            None,
                                            None,
                                            &t,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.state.clear_project_folder(&agent_id);
                                            cx.notify();
                                        })),
                                    )
                                }),
                        )
                })
                .child({
                    let current = a.agent.permission_level;
                    let mut chips = div().flex().flex_wrap().gap(px(5.0));
                    for level in [
                        PermissionLevel::Ask,
                        PermissionLevel::Confined,
                        PermissionLevel::FullAccess,
                    ] {
                        let agent_id = a.agent.id.clone();
                        let label = permission_label(level);
                        chips = chips.child(
                            nv_choice_chip(
                                SharedString::from(format!("insp-perm-{label}")),
                                label,
                                None,
                                current == level,
                                &t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.set_agent_permission(&agent_id, level);
                                cx.notify();
                            })),
                        );
                    }
                    nv_card(NvCardElevation::Flat, NvCardPadding::Sm, &t)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(section_title("Permissions", &t))
                        .child(chips)
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .line_height(relative(1.5))
                                .text_color(if current == PermissionLevel::FullAccess {
                                    t.warn
                                } else {
                                    t.text_3
                                })
                                .child(permission_hint(
                                    a.agent.runtime_kind,
                                    a.agent.acp_flavor,
                                    current,
                                )),
                        )
                })
                .child({
                    let agent_id = a.agent.id.clone();
                    let active_flavor = if a.agent.runtime_kind == AgentRuntimeKind::AcpCli {
                        a.agent.acp_flavor
                    } else {
                        None
                    };
                    let options: &[(Option<AcpFlavor>, &str)] = &[
                        (Some(AcpFlavor::Antigravity), "Antigravity"),
                        (Some(AcpFlavor::Codex), "Codex"),
                        (Some(AcpFlavor::Grok), "Grok Build"),
                        (Some(AcpFlavor::ClaudeCode), "Claude"),
                        (Some(AcpFlavor::Muse), "Muse"),
                        (Some(AcpFlavor::OpenCode), "OpenCode"),
                        (Some(AcpFlavor::Pi), "Pi"),
                        (None, "Native API"),
                    ];
                    let mut chips = div().flex().flex_wrap().gap(px(5.0));
                    for &(fl, label) in options {
                        let aid = agent_id.clone();
                        chips = chips.child(
                            nv_choice_chip(
                                SharedString::from(format!("insp-rt-{label}")),
                                label,
                                None,
                                active_flavor == fl,
                                &t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.set_agent_provider(&aid, fl);
                                cx.notify();
                            })),
                        );
                    }
                    let mut section = nv_card(NvCardElevation::Flat, NvCardPadding::Sm, &t)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_3)
                                .child("Crew Runtime"),
                        )
                        .child(chips);
                    if let Some(fl) = active_flavor {
                        section = section.child(
                            nv_button(
                                "insp-apply-all-crew",
                                "Apply to all crew",
                                NvButtonVariant::Secondary,
                                NvButtonSize::Sm,
                                None,
                                None,
                                &t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.apply_cli_provider_to_crew(fl);
                                cx.notify();
                            })),
                        );
                    }
                    section
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_3)
                                .child("SOUL.md"),
                        )
                        .child(
                            nv_card(NvCardElevation::Flat, NvCardPadding::Sm, &t)
                                .text_size(px(TEXT_META))
                                .line_height(relative(1.5))
                                .text_color(t.text_2)
                                .child(a.agent.system_soul.clone()),
                        ),
                );
        }

        div()
            .flex_1()
            .min_h_0()
            .h_full()
            .flex()
            .flex_col()
            .child(topbar)
            .child(nv_scroll_y_stretch(
                "insp-scroll",
                &self.inspector_scroll,
                body,
            ))
            .child(
                div()
                    .px(px(14.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(t.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(t.accent))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_3)
                                    .truncate()
                                    .child(addr_url),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                nv_button(
                                    "insp-agent-setup",
                                    "Setup",
                                    NvButtonVariant::Ghost,
                                    NvButtonSize::Sm,
                                    None,
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.reopen_agent_setup_screen();
                                    cx.notify();
                                })),
                            )
                            .child(
                                nv_button(
                                    "insp-permissions",
                                    "Permissions",
                                    NvButtonVariant::Ghost,
                                    NvButtonSize::Sm,
                                    None,
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.reopen_permissions_screen();
                                    cx.notify();
                                })),
                            )
                            .child(
                                nv_button(
                                    "insp-providers",
                                    "Providers",
                                    NvButtonVariant::Ghost,
                                    NvButtonSize::Sm,
                                    None,
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.active_page = crate::state::NavPage::Plugins;
                                    this.state.active_plugin_tab =
                                        crate::state::PluginTab::Providers;
                                    this.state.refresh_cli_subscriptions();
                                    cx.notify();
                                })),
                            )
                            .child(
                                nv_button(
                                    "insp-copy",
                                    "",
                                    NvButtonVariant::Ghost,
                                    NvButtonSize::Sm,
                                    Some(IconName::Copy),
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        addr_copy.clone(),
                                    ));
                                    this.state.toast_message = Some("Copied host URL".into());
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .into_any_element()
    }
}

fn section_title(label: &'static str, t: &NomiTokens) -> gpui::Div {
    div()
        .text_size(px(TEXT_META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_3)
        .child(label)
}

fn kv_line(label: &'static str, value: impl Into<gpui::SharedString>, t: &NomiTokens) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(div().text_size(px(TEXT_META)).text_color(t.text_3).child(label))
        .child(
            div()
                .min_w_0()
                .text_size(px(TEXT_META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text)
                .truncate()
                .child(value.into()),
        )
}
