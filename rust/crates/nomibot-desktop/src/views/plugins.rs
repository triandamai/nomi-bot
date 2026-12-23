use gpui::{div, prelude::*, px, ClipboardItem, Context, FontWeight, IntoElement, SharedString};
use gpui_component::input::Input;
use gpui_component::IconName;
use nomibot_core::{AcpFlavor, Command, MemoryDraft, MemoryKind, MemoryScopeKind, ProviderKind};

use crate::ds::blocks::{nv_setting_row, nv_state_banner, NvStateKind};
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{
    nv_badge, nv_button, nv_card, nv_choice_chip, NvBadgeTone, NvButtonSize, NvButtonVariant,
    NvCardElevation, NvCardPadding,
};
use crate::ds::shells::{nv_scroll_y, nv_top_bar};
use crate::ds::tokens::{
    grant_preset_label, memory_backend_label, provider_kind_label, tool_kind_label, NomiTokens,
    TEXT_META,
};
use crate::state::{provider_preset_defaults, PluginTab};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_plugins_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let plugins = self.state.plugins.clone();
        let mem = self.state.memory.clone();

        let topbar = nv_top_bar(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child("Plugins Studio")
                .into_any_element(),
            div().into_any_element(),
            true,
            &t,
        );

        let tabs = [
            (PluginTab::Tools, "Tools"),
            (PluginTab::Mcp, "MCP"),
            (PluginTab::Skills, "Skills"),
            (PluginTab::Providers, "Providers"),
            (PluginTab::Context, "Context"),
            (PluginTab::Memory, "Memory"),
        ];

        let mut seg = nv_segmented_track(&t);
        for (tab, label) in tabs {
            seg = seg.child(
                nv_segmented_option(
                    SharedString::from(format!("pl-tab-{label}")),
                    label,
                    None,
                    self.state.active_plugin_tab == tab,
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.active_plugin_tab = tab;
                    cx.notify();
                })),
            );
        }

        let mut body = div()
            .w_full()
            .max_w(px(860.0))
            .flex_shrink_0()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(div().flex().child(seg));

        match self.state.active_plugin_tab {
            PluginTab::Tools => {
                body = body.child(
                    nv_card(NvCardElevation::Flat, NvCardPadding::Sm, &t)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(180.0)).child(Input::new(&self.tool_name_input)))
                        .child(div().flex_1().min_w_0().child(Input::new(&self.tool_url_input)))
                        .child(
                            nv_button(
                                "pl-add-tool",
                                "Add Tool",
                                NvButtonVariant::Primary,
                                NvButtonSize::Sm,
                                Some(IconName::Plus),
                                None,
                                &t,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                let name = this.tool_name_input.read(cx).value().to_string();
                                let url = this.tool_url_input.read(cx).value().to_string();
                                this.state.create_sample_http_tool(&name, &url);
                                this.tool_name_input
                                    .update(cx, |s, cx| s.set_value("", window, cx));
                                this.tool_url_input
                                    .update(cx, |s, cx| s.set_value("", window, cx));
                                cx.notify();
                            })),
                        ),
                );
                let tools = plugins.map(|p| p.custom_tools).unwrap_or_default();
                if tools.is_empty() {
                    body = body.child(nv_state_banner(
                        NvStateKind::Empty,
                        "No custom tools installed",
                        Some("Add an HTTP endpoint above or drop a WASM/script manifest into your plugins folder.".into()),
                        None,
                        &t,
                    ));
                } else {
                    let mut list = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t).overflow_hidden();
                    let last = tools.len().saturating_sub(1);
                    for (i, tool) in tools.into_iter().enumerate() {
                        list = list.child(nv_setting_row(
                            tool.name,
                            Some(tool.description.into()),
                            nv_badge(tool_kind_label(tool.kind), NvBadgeTone::Accent, false, &t)
                                .into_any_element(),
                            i == last,
                            &t,
                        ));
                    }
                    body = body.child(list);
                }
            }
            PluginTab::Mcp => {
                body = body.child(
                    div().flex().child(
                        nv_button(
                            "pl-add-mcp",
                            "Create Incoming MCP Grant",
                            NvButtonVariant::Primary,
                            NvButtonSize::Sm,
                            Some(IconName::Plus),
                            None,
                            &t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.create_mcp_grant("External MCP Client");
                            cx.notify();
                        })),
                    ),
                );
                if let Some(tok) = &self.state.last_mcp_grant_token {
                    let tok_copy = tok.clone();
                    body = body.child(nv_state_banner(
                        NvStateKind::Cost,
                        "New MCP bearer token ready",
                        Some(tok.clone().into()),
                        Some(
                            nv_button(
                                "pl-copy-tok",
                                "Copy",
                                NvButtonVariant::Secondary,
                                NvButtonSize::Sm,
                                Some(IconName::Copy),
                                None,
                                &t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(tok_copy.clone()));
                                this.state.toast_message = Some("Copied MCP bearer token".into());
                                cx.notify();
                            }))
                            .into_any_element(),
                        ),
                        &t,
                    ));
                }
                let grants = plugins.map(|p| p.mcp_grants).unwrap_or_default();
                if grants.is_empty() {
                    body = body.child(nv_state_banner(
                        NvStateKind::Empty,
                        "No MCP grants yet",
                        Some("Issue a scoped bearer token so Cursor, Obsidian, or other MCP clients can reach your crew.".into()),
                        None,
                        &t,
                    ));
                } else {
                    let mut list = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t).overflow_hidden();
                    let last = grants.len().saturating_sub(1);
                    for (i, g) in grants.into_iter().enumerate() {
                        let gid = g.id.clone();
                        list = list.child(nv_setting_row(
                            g.client_name,
                            Some(grant_preset_label(g.preset).into()),
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(if g.revoked {
                                    nv_badge("Revoked", NvBadgeTone::Danger, true, &t)
                                } else {
                                    nv_badge("Active", NvBadgeTone::Accent, true, &t)
                                })
                                .when(!g.revoked, |d| {
                                    d.child(
                                        nv_button(
                                            SharedString::from(format!("rev-g-{gid}")),
                                            "Revoke",
                                            NvButtonVariant::Ghost,
                                            NvButtonSize::Sm,
                                            None,
                                            None,
                                            &t,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let _ = this.state.dispatch(
                                                Command::RevokeMcpServerGrant {
                                                    grant_id: gid.clone(),
                                                },
                                            );
                                            cx.notify();
                                        })),
                                    )
                                })
                                .into_any_element(),
                            i == last,
                            &t,
                        ));
                    }
                    body = body.child(list);
                }
            }
            PluginTab::Skills => {
                let skills = plugins.map(|p| p.skills).unwrap_or_default();
                if skills.is_empty() {
                    body = body.child(nv_state_banner(
                        NvStateKind::Empty,
                        "No skills discovered",
                        Some("Drop SKILL.md folders into your workspace skills directory to invoke them with $slug.".into()),
                        None,
                        &t,
                    ));
                } else {
                    let mut list = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t).overflow_hidden();
                    let last = skills.len().saturating_sub(1);
                    for (i, s) in skills.into_iter().enumerate() {
                        list = list.child(nv_setting_row(
                            format!("${}", s.slug),
                            Some(s.description.into()),
                            nv_badge(s.source_root, NvBadgeTone::Neutral, false, &t)
                                .into_any_element(),
                            i == last,
                            &t,
                        ));
                    }
                    body = body.child(list);
                }
            }
            PluginTab::Providers => {
                body = body.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child("Subscription accounts"),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_META))
                                        .text_color(t.text_3)
                                        .child("Connect Claude Pro/Max, ChatGPT Plus/Pro, or Gemini through their official CLIs."),
                                ),
                        )
                        .child(
                            nv_button(
                                "pl-sub-refresh",
                                "Refresh",
                                NvButtonVariant::Ghost,
                                NvButtonSize::Sm,
                                None,
                                None,
                                &t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.refresh_cli_subscriptions();
                                cx.notify();
                            })),
                        ),
                );

                let subs = self.state.cli_subscriptions.clone();
                let mut sub_card = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t)
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden();
                let sub_last = subs.len().saturating_sub(1);
                for (i, sub) in subs.into_iter().enumerate() {
                    let installed = sub.binary_path.is_some();
                    let ready = installed && sub.authenticated;
                    let is_active_for_crew = self.state.default_cli_flavor == Some(sub.spec.flavor);
                    let (badge_text, badge_tone) = if is_active_for_crew {
                        ("Active for Crew", NvBadgeTone::Accent)
                    } else if ready {
                        ("Ready", NvBadgeTone::Accent)
                    } else if installed {
                        ("Sign in", NvBadgeTone::Warn)
                    } else {
                        ("Not installed", NvBadgeTone::Neutral)
                    };
                    let detail = if let Some(path) = &sub.binary_path {
                        match &sub.version {
                            Some(ver) => format!("{ver} · {}", path.display()),
                            None => format!("{} · {}", sub.spec.plan_hint, path.display()),
                        }
                    } else {
                        format!("Install: {}", sub.spec.install_hint)
                    };
                    let flavor = sub.spec.flavor;
                    let login_cmd = sub.spec.login_cmd;
                    let install_hint = sub.spec.install_hint;

                    let actions = if installed {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(nv_badge(badge_text, badge_tone, ready, &t))
                            .child(
                                nv_button(
                                    SharedString::from(format!("sub-login-{}", sub.spec.binary)),
                                    "Sign in",
                                    NvButtonVariant::Secondary,
                                    NvButtonSize::Sm,
                                    None,
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.launch_cli_login(login_cmd);
                                    cx.notify();
                                })),
                            )
                            .child(
                                nv_button(
                                    SharedString::from(format!("sub-use-{}", sub.spec.binary)),
                                    "Use with Crew",
                                    if ready {
                                        NvButtonVariant::Primary
                                    } else {
                                        NvButtonVariant::Ghost
                                    },
                                    NvButtonSize::Sm,
                                    None,
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.connect_subscription_crew(flavor);
                                    cx.notify();
                                })),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(nv_badge(badge_text, badge_tone, false, &t))
                            .child(
                                nv_button(
                                    SharedString::from(format!("sub-copy-{}", sub.spec.binary)),
                                    "Copy install",
                                    NvButtonVariant::Secondary,
                                    NvButtonSize::Sm,
                                    Some(IconName::Copy),
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        install_hint.to_owned(),
                                    ));
                                    this.state.toast_message =
                                        Some(format!("Copied `{install_hint}`"));
                                    cx.notify();
                                })),
                            )
                            .into_any_element()
                    };

                    sub_card = sub_card.child(nv_setting_row(
                        sub.spec.label,
                        Some(detail.into()),
                        actions,
                        i == sub_last && flavor != AcpFlavor::Antigravity,
                        &t,
                    ));
                    if flavor == AcpFlavor::Antigravity {
                        let mut agy_bar = div()
                            .w_full()
                            .px(px(16.0))
                            .pb(px(12.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.antigravity_code_input)),
                            )
                            .child(
                                nv_button(
                                    "pl-agy-save-code",
                                    "Save code",
                                    NvButtonVariant::Secondary,
                                    NvButtonSize::Sm,
                                    None,
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.submit_antigravity_auth_code(window, cx);
                                })),
                            );
                        if self.state.antigravity_auth_code_saved {
                            agy_bar = agy_bar
                                .child(nv_badge("Code saved", NvBadgeTone::Accent, true, &t))
                                .child(
                                    nv_button(
                                        "pl-agy-clear-code",
                                        "Clear",
                                        NvButtonVariant::Ghost,
                                        NvButtonSize::Sm,
                                        None,
                                        None,
                                        &t,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.clear_antigravity_auth_code();
                                        cx.notify();
                                    })),
                                );
                        }
                        if i != sub_last {
                            agy_bar = agy_bar.border_b_1().border_color(t.border);
                        }
                        sub_card = sub_card.child(agy_bar);
                    }
                }
                body = body.child(sub_card);

                let active_preset = self.state.selected_provider_preset;
                let preset_info = provider_preset_defaults(active_preset);
                let preset_choices = [
                    (ProviderKind::Anthropic, "Anthropic"),
                    (ProviderKind::OpenAiCompatible, "OpenAI"),
                    (ProviderKind::Gemini, "Gemini"),
                    (ProviderKind::OpenRouter, "OpenRouter"),
                    (ProviderKind::DeepSeek, "DeepSeek"),
                    (ProviderKind::Ollama, "Ollama"),
                ];
                let mut preset_row = div().flex().flex_wrap().gap(px(6.0));
                for (kind, label) in preset_choices {
                    preset_row = preset_row.child(
                        nv_choice_chip(
                            SharedString::from(format!("pr-preset-{label}")),
                            label,
                            None,
                            active_preset == kind,
                            &t,
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.state.selected_provider_preset = kind;
                            let info = provider_preset_defaults(kind);
                            this.provider_model_input
                                .update(cx, |s, cx| s.set_value(info.default_model, window, cx));
                            cx.notify();
                        })),
                    );
                }

                body = body
                    .child(
                        div()
                            .pt(px(8.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child("Direct API providers"),
                            )
                            .child(
                                div()
                                    .text_size(px(TEXT_META))
                                    .text_color(t.text_3)
                                    .child(crate::state::API_KEY_STORAGE_NOTE),
                            ),
                    )
                    .child(
                        nv_card(NvCardElevation::Flat, NvCardPadding::Md, &t)
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(preset_row)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .w(px(220.0))
                                            .child(Input::new(&self.provider_model_input)),
                                    )
                                    .when(preset_info.secret_key.is_some(), |d| {
                                        d.child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(Input::new(&self.provider_key_input)),
                                        )
                                    })
                                    .child(
                                        nv_button(
                                            "pl-save-provider",
                                            "Save provider",
                                            NvButtonVariant::Primary,
                                            NvButtonSize::Sm,
                                            Some(IconName::Check),
                                            None,
                                            &t,
                                        )
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let kind = this.state.selected_provider_preset;
                                            let model = this
                                                .provider_model_input
                                                .read(cx)
                                                .value()
                                                .to_string();
                                            let key = this
                                                .provider_key_input
                                                .read(cx)
                                                .value()
                                                .to_string();
                                            this.state.save_api_provider(kind, &model, &key);
                                            this.provider_key_input
                                                .update(cx, |s, cx| s.set_value("", window, cx));
                                            cx.notify();
                                        })),
                                    ),
                            ),
                    );

                let providers = plugins.map(|p| p.providers).unwrap_or_default();
                if providers.is_empty() {
                    body = body.child(nv_state_banner(
                        NvStateKind::Empty,
                        "No providers configured",
                        Some("Add OpenAI-compatible, Anthropic, Gemini, or local Ollama endpoints.".into()),
                        None,
                        &t,
                    ));
                } else {
                    let mut list = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t)
                        .w_full()
                        .flex()
                        .flex_col()
                        .overflow_hidden();
                    let last = providers.len().saturating_sub(1);
                    for (i, pr) in providers.into_iter().enumerate() {
                        let connected = match pr.api_key_secret.as_deref() {
                            Some(k) => self.state.engine.has_provider_secret(k),
                            None => true,
                        };
                        list = list.child(nv_setting_row(
                            pr.label,
                            Some(format!("{} · {}", pr.default_model, pr.base_url).into()),
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(nv_badge(
                                    if connected { "Connected" } else { "API key needed" },
                                    if connected {
                                        NvBadgeTone::Accent
                                    } else {
                                        NvBadgeTone::Warn
                                    },
                                    connected,
                                    &t,
                                ))
                                .child(nv_badge(
                                    provider_kind_label(pr.kind),
                                    NvBadgeTone::Neutral,
                                    false,
                                    &t,
                                ))
                                .into_any_element(),
                            i == last,
                            &t,
                        ));
                    }
                    body = body.child(list);
                }
            }
            PluginTab::Context => {
                let ctx_list = plugins.map(|p| p.context_providers).unwrap_or_default();
                if ctx_list.is_empty() {
                    body = body.child(nv_state_banner(
                        NvStateKind::Empty,
                        "No context providers registered",
                        Some("Register local files, docs, or dynamic sources to reference with @ in chat.".into()),
                        None,
                        &t,
                    ));
                } else {
                    let mut list = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t).overflow_hidden();
                    let last = ctx_list.len().saturating_sub(1);
                    for (i, cp) in ctx_list.into_iter().enumerate() {
                        list = list.child(nv_setting_row(
                            cp.name,
                            Some(cp.description.into()),
                            nv_badge(
                                format!("{} tok", cp.token_budget),
                                NvBadgeTone::Neutral,
                                false,
                                &t,
                            )
                            .into_any_element(),
                            i == last,
                            &t,
                        ));
                    }
                    body = body.child(list);
                }
            }
            PluginTab::Memory => {
                body = body.child(
                    nv_card(NvCardElevation::Flat, NvCardPadding::Sm, &t)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().min_w_0().child(Input::new(&self.memory_input)))
                        .child(
                            nv_button(
                                "pl-save-mem",
                                "Save",
                                NvButtonVariant::Primary,
                                NvButtonSize::Sm,
                                Some(IconName::Plus),
                                None,
                                &t,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit_memory(window, cx);
                            })),
                        ),
                );
                if let Some(m) = mem {
                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(nv_badge(
                                memory_backend_label(m.backend.kind),
                                NvBadgeTone::Neutral,
                                false,
                                &t,
                            ))
                            .child(
                                div()
                                    .text_size(px(TEXT_META))
                                    .text_color(t.text_3)
                                    .child(format!("{} stored item(s)", m.total_count)),
                            ),
                    );
                    if m.items.is_empty() {
                        body = body.child(nv_state_banner(
                            NvStateKind::Empty,
                            "No memories saved yet",
                            Some("Save facts, preferences, or goals so your crew remembers them across sessions.".into()),
                            None,
                            &t,
                        ));
                    } else {
                        let mut list = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t).overflow_hidden();
                        let last = m.items.len().saturating_sub(1);
                        for (i, item) in m.items.into_iter().enumerate() {
                            let mid = item.id.clone();
                            list = list.child(nv_setting_row(
                                item.content,
                                None,
                                nv_button(
                                    SharedString::from(format!("del-m-{mid}")),
                                    "",
                                    NvButtonVariant::Ghost,
                                    NvButtonSize::Sm,
                                    Some(IconName::Delete),
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let _ = this.state.dispatch(Command::DeleteMemory {
                                        memory_id: mid.clone(),
                                    });
                                    cx.notify();
                                }))
                                .into_any_element(),
                                i == last,
                                &t,
                            ));
                        }
                        body = body.child(list);
                    }
                }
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
            .child(nv_scroll_y("plugins-scroll", &self.plugins_scroll, body))
    }

    pub fn submit_memory(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let val = self.memory_input.read(cx).value().to_string();
        if !val.trim().is_empty() {
            let _ = self.state.dispatch(Command::UpsertMemory {
                draft: MemoryDraft {
                    id: None,
                    content: val,
                    kind: MemoryKind::Fact,
                    scope: MemoryScopeKind::GlobalUser,
                    scope_id: None,
                    pinned: false,
                },
            });
            self.memory_input
                .update(cx, |s, cx| s.set_value("", window, cx));
            self.state.toast_message = Some("Saved to memory".into());
            cx.notify();
        }
    }
}
