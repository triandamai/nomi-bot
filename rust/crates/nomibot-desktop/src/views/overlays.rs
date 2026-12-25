use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use gpui_component::input::Input;
use gpui_component::scroll::ScrollableElement;
use gpui_component::{Icon, IconName};
use nomibot_agent::CliAuthStatus;
use nomibot_core::{AcpFlavor, AgentRuntimeKind};

use crate::ds::blocks::nv_agent_shape;
use crate::ds::shapes::{resolve_agent_look, AgentShapeName, AgentTone};
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{
    nv_badge, nv_button, nv_choice_chip, nv_dialog_overlay, nv_toast, NvBadgeTone, NvButtonSize,
    NvButtonVariant, NvToastKind,
};
use crate::ds::shells::command_palette::nv_command_group_label;
use crate::ds::shells::nv_command_palette;
use crate::ds::tokens::{CrewId, NomiTokens, R_MD, R_SM, TEXT_CONTROL, TEXT_META};
use crate::state::{
    ModelFetchState, ModelPickerProvider, NavPage, MODEL_PICKER_API_PROVIDERS,
    MODEL_PICKER_CLI_PROVIDERS,
};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_overlays(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let mut layers: Vec<AnyElement> = Vec::new();

        if let Some(msg) = self.state.status_banner.clone() {
            layers.push(
                div()
                    .absolute()
                    .top(px(46.0))
                    .right(px(20.0))
                    .id("toast-status")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.status_banner = None;
                        cx.notify();
                    }))
                    .child(nv_toast(msg, NvToastKind::Warning, &t))
                    .into_any_element(),
            );
        } else if let Some(msg) = self.state.toast_message.clone() {
            layers.push(
                div()
                    .absolute()
                    .top(px(46.0))
                    .right(px(20.0))
                    .id("toast-ok")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.toast_message = None;
                        cx.notify();
                    }))
                    .child(nv_toast(msg, NvToastKind::Success, &t))
                    .into_any_element(),
            );
        }

        if self.state.command_palette_open {
            let q = self.state.command_query.trim().to_lowercase();
            let mut results = div().flex().flex_col().pb(px(10.0));

            let nav_entries = [
                (NavPage::ShowcaseSession, IconName::Inbox, "All Components Session", "Every bubble & block in one crew thread"),
                (NavPage::Home, IconName::LayoutDashboard, "Home", "Hero composer & quick starts"),
                (NavPage::Chats, IconName::Inbox, "Crew Chats", "Direct conversations"),
                (NavPage::Channels, IconName::Globe, "Project Rooms", "Multi-agent shared rooms"),
                (NavPage::Organization, IconName::Building2, "Organization", "Projects, plans, Studio & automations"),
                (NavPage::Scout, IconName::Bell, "Scout", "Follow-ups & quiet routines"),
                (NavPage::Workflows, IconName::GalleryVerticalEnd, "Workflows", "DAG pipelines"),
                (NavPage::Plugins, IconName::Settings2, "Plugins Studio", "Tools, MCP, skills & memory"),
                (NavPage::Host, IconName::SquareTerminal, "Remote Host", "Mobile remote pairing"),
                (NavPage::DesignSystem, IconName::Palette, "Design System", "Live Nomi v4 /ds showcase"),
            ];

            let mut nav_hits = Vec::new();
            for (page, icon, label, hint) in nav_entries {
                if q.is_empty()
                    || label.to_lowercase().contains(&q)
                    || hint.to_lowercase().contains(&q)
                {
                    nav_hits.push((page, icon, label, hint));
                }
            }

            if !nav_hits.is_empty() {
                results = results.child(nv_command_group_label("Pages", &t));
                for (page, icon, label, hint) in nav_hits {
                    results = results.child(
                        div()
                            .id(SharedString::from(format!("cmd-nav-{label}")))
                            .mx(px(8.0))
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(R_SM))
                            .hover(|s| s.bg(t.surface_hover))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.active_page = page;
                                this.state.command_palette_open = false;
                                this.state.refresh_all();
                                this.state.refresh_organization();
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(Icon::new(icon).size(px(15.0)).text_color(t.text_3))
                                    .child(
                                        div()
                                            .text_size(px(TEXT_CONTROL))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(t.text)
                                            .child(label),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(TEXT_META))
                                    .text_color(t.text_3)
                                    .child(hint),
                            ),
                    );
                }
            }

            if q.is_empty()
                || "console".contains(&q)
                || "logs".contains(&q)
                || "toggle console".contains(&q)
            {
                results = results.child(nv_command_group_label("Actions", &t));
                results = results.child(
                    div()
                        .id("cmd-act-console")
                        .mx(px(8.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(R_SM))
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.toggle_console();
                            this.state.command_palette_open = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    Icon::new(IconName::SquareTerminal)
                                        .size(px(15.0))
                                        .text_color(t.text_3),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_CONTROL))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text)
                                        .child("Toggle Console"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .text_color(t.text_3)
                                .child("Show or hide the right-side build & host console"),
                        ),
                );
            }
            if q.is_empty()
                || "setup".contains(&q)
                || "agent".contains(&q)
                || "codex".contains(&q)
                || "grok".contains(&q)
                || "antigravity".contains(&q)
                || "claude".contains(&q)
                || "muse".contains(&q)
                || "opencode".contains(&q)
                || "pi".contains(&q)
            {
                results = results.child(
                    div()
                        .id("cmd-act-agent-setup")
                        .mx(px(8.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(R_SM))
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.command_palette_open = false;
                            this.state.reopen_agent_setup_screen();
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    Icon::new(IconName::Bot)
                                        .size(px(15.0))
                                        .text_color(t.text_3),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_CONTROL))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text)
                                        .child("Set Up Coding Agent"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .text_color(t.text_3)
                                .child("Codex, Grok Build, Antigravity, Claude, Muse, OpenCode, Pi"),
                        ),
                );
            }
            if q.is_empty()
                || "permission".contains(&q)
                || "permissions".contains(&q)
                || "screen".contains(&q)
                || "accessibility".contains(&q)
                || "computer".contains(&q)
            {
                results = results.child(
                    div()
                        .id("cmd-act-permissions")
                        .mx(px(8.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(R_SM))
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.command_palette_open = false;
                            this.state.reopen_permissions_screen();
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    Icon::new(IconName::Settings)
                                        .size(px(15.0))
                                        .text_color(t.text_3),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_CONTROL))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text)
                                        .child("Computer Use Permissions"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .text_color(t.text_3)
                                .child("Screen Recording & Accessibility setup"),
                        ),
                );
            }
            if q.is_empty()
                || "subscription".contains(&q)
                || "claude".contains(&q)
                || "gemini".contains(&q)
                || "gpt".contains(&q)
                || "codex".contains(&q)
                || "provider".contains(&q)
            {
                results = results.child(
                    div()
                        .id("cmd-act-providers")
                        .mx(px(8.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(R_SM))
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.active_page = NavPage::Plugins;
                            this.state.active_plugin_tab = crate::state::PluginTab::Providers;
                            this.state.command_palette_open = false;
                            this.state.refresh_cli_subscriptions();
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    Icon::new(IconName::Settings)
                                        .size(px(15.0))
                                        .text_color(t.text_3),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_CONTROL))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text)
                                        .child("Connect Subscriptions & Providers"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .text_color(t.text_3)
                                .child("Claude, ChatGPT/Codex, Gemini & API keys"),
                        ),
                );
            }

            let agents = self
                .state
                .overview
                .as_ref()
                .map(|o| o.agents.clone())
                .unwrap_or_default();
            let agent_hits: Vec<_> = agents
                .into_iter()
                .filter(|a| {
                    q.is_empty()
                        || a.agent.name.to_lowercase().contains(&q)
                        || a.agent.title.to_lowercase().contains(&q)
                })
                .collect();

            if !agent_hits.is_empty() {
                results = results.child(nv_command_group_label("Crew", &t));
                for a in agent_hits {
                    let aid = a.agent.id.clone();
                    let crew = CrewId::from_agent(&a.agent.id, &a.agent.avatar_seed);
                    let (shape, tone) = resolve_agent_look(&a.agent.id, &a.agent.avatar_seed);
                    results = results.child(
                        div()
                            .id(SharedString::from(format!("cmd-ag-{aid}")))
                            .mx(px(8.0))
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(R_SM))
                            .hover(|s| s.bg(t.surface_hover))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.selected_agent_id = aid.clone();
                                this.state.active_page = NavPage::Chats;
                                this.state.command_palette_open = false;
                                this.state.reset_chat_pagination();
                                this.state.refresh_all();
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(nv_agent_shape(shape, tone, 20.0, true))
                                    .child(
                                        div()
                                            .text_size(px(TEXT_CONTROL))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(t.text)
                                            .child(a.agent.name),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(TEXT_META))
                                    .text_color(t.text_3)
                                    .child(crew.role_hint()),
                            ),
                    );
                }
            }

            let show_sign_out = self.state.auth.is_authenticated()
                && (q.is_empty()
                    || "sign out".contains(&q)
                    || "log out".contains(&q)
                    || "account".contains(&q));
            if show_sign_out {
                let email_hint = self
                    .state
                    .auth
                    .session
                    .as_ref()
                    .map(|s| s.email.clone())
                    .unwrap_or_else(|| "Return to login".into());
                results = results.child(nv_command_group_label("Account", &t));
                results = results.child(
                    div()
                        .id("cmd-sign-out")
                        .mx(px(8.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(R_SM))
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sign_out(window, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    Icon::new(IconName::CircleUser)
                                        .size(px(15.0))
                                        .text_color(t.text_3),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_CONTROL))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text)
                                        .child("Sign out"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .text_color(t.text_3)
                                .child(email_hint),
                        ),
                );
            }

            layers.push(
                nv_command_palette(
                    Input::new(&self.command_search_input)
                        .appearance(false)
                        .into_any_element(),
                    nv_button(
                        "cmd-close",
                        "",
                        NvButtonVariant::Ghost,
                        NvButtonSize::Sm,
                        Some(IconName::Close),
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.command_palette_open = false;
                        cx.notify();
                    }))
                    .into_any_element(),
                    div()
                        .max_h(px(360.0))
                        .overflow_y_scrollbar()
                        .child(results)
                        .into_any_element(),
                    &t,
                )
                .into_any_element(),
            );
        }

        layers.extend(self.render_organization_dialog(&t, cx));

        if self.state.new_crew_dialog_open {
            let active_tone = self.state.new_crew_tone;
            let active_shape = self.state.new_crew_shape;

            let mut tone_row = div().flex().flex_wrap().gap(px(8.0));
            for tone in AgentTone::ALL {
                let selected = active_tone == *tone;
                let tone_val = *tone;
                tone_row = tone_row.child(
                    div()
                        .id(SharedString::from(format!("pick-t-{}", tone.slug())))
                        .px(px(8.0))
                        .py(px(5.0))
                        .rounded(px(R_MD))
                        .bg(if selected { t.surface_2 } else { t.bg })
                        .border_1()
                        .border_color(if selected { t.accent } else { t.border })
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.new_crew_tone = tone_val;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w(px(14.0))
                                .h(px(14.0))
                                .rounded_full()
                                .bg(tone.gradient_background()),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(if selected { t.text } else { t.text_3 })
                                .child(tone.label()),
                        ),
                );
            }

            let mut shape_grid = div().flex().flex_wrap().gap(px(6.0));
            for shape in AgentShapeName::ALL {
                let selected = active_shape == *shape;
                let shape_val = *shape;
                shape_grid = shape_grid.child(
                    div()
                        .id(SharedString::from(format!("pick-s-{}", shape.slug())))
                        .w(px(68.0))
                        .py(px(7.0))
                        .rounded(px(R_MD))
                        .bg(if selected { t.surface_2 } else { t.bg })
                        .border_1()
                        .border_color(if selected { t.accent } else { t.border })
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(4.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.new_crew_shape = shape_val;
                            cx.notify();
                        }))
                        .child(nv_agent_shape(shape_val, active_tone, 26.0, true))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(if selected { t.text } else { t.text_3 })
                                .truncate()
                                .child(shape.label()),
                        ),
                );
            }

            let runtime_seg = nv_segmented_track(&t)
                .child(
                    nv_segmented_option(
                        "nc-rt-native",
                        "Native Engine",
                        Some(IconName::Bot),
                        self.state.new_crew_runtime == AgentRuntimeKind::Native,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.new_crew_runtime = AgentRuntimeKind::Native;
                        cx.notify();
                    })),
                )
                .child(
                    nv_segmented_option(
                        "nc-rt-acp",
                        "External ACP CLI",
                        Some(IconName::SquareTerminal),
                        self.state.new_crew_runtime == AgentRuntimeKind::AcpCli,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.new_crew_runtime = AgentRuntimeKind::AcpCli;
                        cx.notify();
                    })),
                );

            let body = div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(div().text_size(px(TEXT_META)).font_weight(FontWeight::MEDIUM).text_color(t.text_2).child("Name"))
                        .child(Input::new(&self.new_crew_name_input)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(div().text_size(px(TEXT_META)).font_weight(FontWeight::MEDIUM).text_color(t.text_2).child("Runtime"))
                        .child(runtime_seg),
                )
                .when(self.state.new_crew_runtime == AgentRuntimeKind::AcpCli, |d| {
                    let flavors = [
                        (AcpFlavor::Codex, "Codex"),
                        (AcpFlavor::Grok, "Grok Build"),
                        (AcpFlavor::Antigravity, "Antigravity"),
                        (AcpFlavor::ClaudeCode, "Claude"),
                        (AcpFlavor::Muse, "Muse"),
                        (AcpFlavor::OpenCode, "OpenCode"),
                        (AcpFlavor::Pi, "Pi"),
                        (AcpFlavor::GeminiCli, "Gemini CLI"),
                        (AcpFlavor::Cursor, "Cursor CLI"),
                    ];
                    let mut row = div().flex().flex_wrap().gap(px(6.0));
                    for (fl, label) in flavors {
                        row = row.child(
                            nv_choice_chip(
                                SharedString::from(format!("nc-fl-{label}")),
                                label,
                                None,
                                self.state.new_crew_acp_flavor == fl,
                                &t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.new_crew_acp_flavor = fl;
                                cx.notify();
                            })),
                        );
                    }
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(TEXT_META))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text_2)
                                    .child("Subscription CLI"),
                            )
                            .child(row),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(div().text_size(px(TEXT_META)).font_weight(FontWeight::MEDIUM).text_color(t.text_2).child("Tone"))
                        .child(tone_row),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(div().text_size(px(TEXT_META)).font_weight(FontWeight::MEDIUM).text_color(t.text_2).child("Shape (Nomi polar library)"))
                        .child(shape_grid),
                )
                .into_any_element();

            let footer = div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    nv_button(
                        "nc-cancel",
                        "Cancel",
                        NvButtonVariant::Secondary,
                        NvButtonSize::Sm,
                        None,
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.new_crew_dialog_open = false;
                        cx.notify();
                    })),
                )
                .child(
                    nv_button(
                        "nc-submit",
                        "Create Crew",
                        NvButtonVariant::Primary,
                        NvButtonSize::Sm,
                        Some(IconName::Plus),
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.submit_new_crew(window, cx);
                    })),
                )
                .into_any_element();

            layers.push(
                nv_dialog_overlay(
                    "New crew member",
                    Some("Pick a name, runtime engine, polar shape, and gradient tone.".into()),
                    520.0,
                    body,
                    Some(footer),
                    nv_button(
                        "nc-close-x",
                        "",
                        NvButtonVariant::Ghost,
                        NvButtonSize::Sm,
                        Some(IconName::Close),
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.new_crew_dialog_open = false;
                        cx.notify();
                    }))
                    .into_any_element(),
                    &t,
                )
                .into_any_element(),
            );
        }

        if self.state.model_picker_open {
            let selected_provider = self.state.model_picker_provider;
            let active_provider = self.state.active_model_picker_provider();
            let active_model = self
                .state
                .selected_agent()
                .map(|a| a.agent.model_id.clone())
                .unwrap_or_default();
            let crew_name = self
                .state
                .selected_agent()
                .map(|a| a.agent.name.clone())
                .unwrap_or_else(|| "Crew".into());

            let mut provider_col = div()
                .w(px(210.0))
                .h(px(340.0))
                .flex_shrink_0()
                .pr(px(10.0))
                .border_r_1()
                .border_color(t.border)
                .overflow_y_scrollbar()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .px(px(8.0))
                        .pb(px(2.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_3)
                        .child("AGENT CLIS"),
                );

            for &prov in MODEL_PICKER_CLI_PROVIDERS {
                let is_sel = selected_provider == prov;
                let ready = match prov {
                    ModelPickerProvider::Cli(fl) => self
                        .state
                        .cli_subscriptions
                        .iter()
                        .find(|s| s.spec.flavor == fl)
                        .is_some_and(|s| {
                            s.binary_path.is_some()
                                && s.auth_status == CliAuthStatus::AuthMaterialDetected
                        }),
                    ModelPickerProvider::Api(_) => false,
                };
                let label = prov.label();
                provider_col = provider_col.child(
                    div()
                        .id(SharedString::from(format!("mp-prov-cli-{label}")))
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(R_SM))
                        .bg(if is_sel {
                            t.surface_2
                        } else {
                            gpui::rgba(0x00000000).into()
                        })
                        .border_1()
                        .border_color(if is_sel {
                            t.border_strong
                        } else {
                            gpui::rgba(0x00000000).into()
                        })
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.model_picker_provider = prov;
                            this.fetch_models_for_provider(prov, false, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(if is_sel {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if is_sel { t.text } else { t.text_2 })
                                .child(label),
                        )
                        .when(ready, |d| {
                            d.child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(t.accent))
                        }),
                );
            }

            provider_col = provider_col.child(
                div()
                    .px(px(8.0))
                    .pt(px(8.0))
                    .pb(px(2.0))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_3)
                    .child("API & LOCAL"),
            );

            for &prov in MODEL_PICKER_API_PROVIDERS {
                let is_sel = selected_provider == prov;
                let label = prov.label();
                provider_col = provider_col.child(
                    div()
                        .id(SharedString::from(format!("mp-prov-api-{label}")))
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(R_SM))
                        .bg(if is_sel {
                            t.surface_2
                        } else {
                            gpui::rgba(0x00000000).into()
                        })
                        .border_1()
                        .border_color(if is_sel {
                            t.border_strong
                        } else {
                            gpui::rgba(0x00000000).into()
                        })
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.model_picker_provider = prov;
                            this.fetch_models_for_provider(prov, false, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(if is_sel {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if is_sel { t.text } else { t.text_2 })
                                .child(label),
                        ),
                );
            }

            let fetch_state = self
                .state
                .model_picker_cache
                .get(&selected_provider)
                .cloned()
                .unwrap_or(ModelFetchState::Idle);
            let apply_all = self.state.model_picker_apply_all;
            let mut models_col = div()
                .flex_1()
                .min_w_0()
                .h(px(340.0))
                .pl(px(12.0))
                .overflow_y_scrollbar()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_3)
                                .child(format!("Live models · {}", selected_provider.label())),
                        )
                        .child(
                            nv_button(
                                "mp-refresh-models",
                                "Refresh",
                                NvButtonVariant::Ghost,
                                NvButtonSize::Sm,
                                Some(IconName::Undo2),
                                None,
                                &t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.fetch_models_for_provider(selected_provider, true, cx);
                            })),
                        ),
                );

            match fetch_state {
                ModelFetchState::Idle | ModelFetchState::Loading => {
                    models_col = models_col.child(
                        div()
                            .w_full()
                            .p(px(18.0))
                            .rounded(px(R_MD))
                            .bg(t.surface_2)
                            .border_1()
                            .border_color(t.border)
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                Icon::new(IconName::LoaderCircle)
                                    .size(px(15.0))
                                    .text_color(t.accent_text),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(t.text_2)
                                    .child(format!(
                                        "Fetching live models from {}…",
                                        selected_provider.label()
                                    )),
                            ),
                    );
                }
                ModelFetchState::Error(msg) => {
                    models_col = models_col.child(
                        div()
                            .w_full()
                            .p(px(16.0))
                            .rounded(px(R_MD))
                            .bg(t.surface_2)
                            .border_1()
                            .border_color(t.border)
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(format!(
                                        "Could not load models from {}",
                                        selected_provider.label()
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(t.text_3)
                                    .child(msg),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        nv_button(
                                            "mp-retry-models",
                                            "Try again",
                                            NvButtonVariant::Secondary,
                                            NvButtonSize::Sm,
                                            None,
                                            None,
                                            &t,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.fetch_models_for_provider(
                                                selected_provider,
                                                true,
                                                cx,
                                            );
                                        })),
                                    ),
                            ),
                    );
                }
                ModelFetchState::Loaded(models) => {
                    for model in models {
                        let is_active =
                            active_provider == selected_provider && active_model == model.id;
                        let mid = model.id.clone();
                        let label_differs = model.label != model.id;
                        models_col = models_col.child(
                            div()
                                .id(SharedString::from(format!("mp-model-{}", model.id)))
                                .w_full()
                                .px(px(12.0))
                                .py(px(10.0))
                                .rounded(px(R_MD))
                                .bg(if is_active { t.accent_soft } else { t.surface_2 })
                                .border_1()
                                .border_color(if is_active { t.accent } else { t.border })
                                .hover(|s| s.bg(t.surface_hover))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.apply_model_picker_selection(
                                        selected_provider,
                                        &mid,
                                        apply_all,
                                    );
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text)
                                                .child(if label_differs {
                                                    model.label
                                                } else {
                                                    model.id.clone()
                                                }),
                                        )
                                        .when(label_differs, |d| {
                                            d.child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(t.text_3)
                                                    .child(model.id),
                                            )
                                        }),
                                )
                                .when(is_active, |d| {
                                    d.child(nv_badge("Active", NvBadgeTone::Accent, true, &t))
                                }),
                        );
                    }
                }
            }

            let body = div()
                .w_full()
                .flex()
                .items_start()
                .child(provider_col)
                .child(models_col)
                .into_any_element();

            let footer = div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    nv_choice_chip(
                        "mp-apply-all",
                        "Apply to all crew",
                        None,
                        self.state.model_picker_apply_all,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.model_picker_apply_all = !this.state.model_picker_apply_all;
                        cx.notify();
                    })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            nv_button(
                                "mp-manage-providers",
                                "Manage Providers",
                                NvButtonVariant::Ghost,
                                NvButtonSize::Sm,
                                None,
                                None,
                                &t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.model_picker_open = false;
                                this.state.active_page = NavPage::Plugins;
                                this.state.active_plugin_tab = crate::state::PluginTab::Providers;
                                this.state.refresh_cli_subscriptions();
                                cx.notify();
                            })),
                        )
                        .child(
                            nv_button(
                                "mp-close",
                                "Done",
                                NvButtonVariant::Secondary,
                                NvButtonSize::Sm,
                                None,
                                None,
                                &t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.model_picker_open = false;
                                cx.notify();
                            })),
                        ),
                )
                .into_any_element();

            layers.push(
                nv_dialog_overlay(
                    "Select provider & model",
                    Some(
                        format!(
                            "Choose a provider, then pick an available model for {crew_name}."
                        )
                        .into(),
                    ),
                    640.0,
                    body,
                    Some(footer),
                    nv_button(
                        "mp-close-x",
                        "",
                        NvButtonVariant::Ghost,
                        NvButtonSize::Sm,
                        Some(IconName::Close),
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.model_picker_open = false;
                        cx.notify();
                    }))
                    .into_any_element(),
                    &t,
                )
                .into_any_element(),
            );
        }

        layers
    }
}
