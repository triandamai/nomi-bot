use gpui::{
    div, prelude::*, px, relative, rgba, AnyElement, ClipboardItem, Context, FontWeight,
    IntoElement, SharedString, Window,
};
use gpui_component::{Icon, IconName, TitleBar};
use nomibot_agent::CliAuthStatus;
use nomibot_core::AcpFlavor;

use crate::ds::blocks::nv_agent_shape;
use crate::ds::primitives::{
    nv_badge, nv_button, nv_card, NvBadgeTone, NvButtonSize, NvButtonVariant, NvCardElevation,
    NvCardPadding,
};
use crate::ds::shells::nv_scroll_y;
use crate::ds::tokens::{NomiTokens, R_LG, R_PILL, R_SM, TEXT_META};
use crate::state::subscription_crew_defaults;
use crate::NomiBotApp;

pub const SETUP_PROVIDER_FLAVORS: &[AcpFlavor] = &[
    AcpFlavor::Codex,
    AcpFlavor::Grok,
    AcpFlavor::Antigravity,
    AcpFlavor::ClaudeCode,
    AcpFlavor::Muse,
    AcpFlavor::OpenCode,
    AcpFlavor::Pi,
];

impl NomiBotApp {
    pub fn render_agent_setup_screen(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let titlebar = TitleBar::new().bg(rgba(0x00000000)).border_b_0();

        let step_dots = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .child(div().w(px(6.0)).h(px(6.0)).rounded(px(R_PILL)).bg(t.text_3))
            .child(div().w(px(6.0)).h(px(6.0)).rounded(px(R_PILL)).bg(t.text_3))
            .child(div().w(px(22.0)).h(px(6.0)).rounded(px(R_PILL)).bg(t.text));

        let ready_count = SETUP_PROVIDER_FLAVORS
            .iter()
            .filter(|flavor| {
                self.state
                    .cli_subscriptions
                    .iter()
                    .find(|s| s.spec.flavor == **flavor)
                    .is_some_and(|s| {
                        s.binary_path.is_some()
                            && s.auth_status == CliAuthStatus::AuthMaterialDetected
                    })
            })
            .count();

        let section_header = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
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
                            .child("Choose an agent provider"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_3)
                            .child(if ready_count > 0 {
                                format!("{ready_count} ready on this machine. Connect one now or skip for later.")
                            } else {
                                "Connect a coding agent CLI now, or skip and configure it later in Plugins → Providers.".into()
                            }),
                    ),
            )
            .child(
                nv_button(
                    "setup-check-again",
                    "Check again",
                    NvButtonVariant::Secondary,
                    NvButtonSize::Sm,
                    Some(IconName::Undo2),
                    None,
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.refresh_cli_subscriptions();
                    cx.notify();
                })),
            );

        let mut list = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t)
            .w_full()
            .rounded(px(R_LG))
            .overflow_hidden()
            .flex()
            .flex_col();

        for (idx, &flavor) in SETUP_PROVIDER_FLAVORS.iter().enumerate() {
            if idx > 0 {
                list = list.child(div().w_full().h(px(1.0)).bg(t.border));
            }
            list = list.child(self.render_setup_provider_row(flavor, &t, cx));
        }

        let primary_bg = t.text;
        let primary_fg = t.bg;
        let primary_hover = if t.dark {
            rgba(0xFFFFFFDD)
        } else {
            rgba(0x111111DD)
        };

        let footer_actions = div()
            .w_full()
            .pt(px(4.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .id("setup-back")
                    .px(px(18.0))
                    .h(px(38.0))
                    .rounded(px(R_PILL))
                    .bg(t.surface_2)
                    .border_1()
                    .border_color(t.border)
                    .text_color(t.text)
                    .hover(move |s| s.bg(t.surface_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.state.agent_setup_reopened_from_app {
                            this.state.agent_setup_reopened_from_app = false;
                            this.state.agent_setup_completed = true;
                        } else {
                            this.state.permissions.completed = false;
                        }
                        cx.notify();
                    }))
                    .child("Back"),
            )
            .child(
                div()
                    .id("setup-skip")
                    .px(px(22.0))
                    .h(px(38.0))
                    .rounded(px(R_PILL))
                    .bg(primary_bg)
                    .text_color(primary_fg)
                    .hover(move |s| s.bg(primary_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.skip_agent_setup();
                        cx.notify();
                    }))
                    .child("Skip for now"),
            );

        let content = div()
            .w_full()
            .max_w(px(640.0))
            .mx_auto()
            .px(px(24.0))
            .py(px(18.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(18.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .child(step_dots)
                    .child(
                        div()
                            .text_size(px(26.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child("Set up your coding agent"),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(t.text_3)
                            .child("Connecting a provider powers your entire crew (Atlas, Koda, Sora, and any new crew you add)."),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(section_header)
                    .child(list),
            )
            .child(footer_actions);

        div()
            .relative()
            .size_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(nv_scroll_y(
                        "agent-setup-scroll",
                        &self.agent_setup_scroll,
                        content,
                    )),
            )
    }

    fn render_setup_provider_row(
        &self,
        flavor: AcpFlavor,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let status = self
            .state
            .cli_subscriptions
            .iter()
            .find(|s| s.spec.flavor == flavor);

        let (default_name, default_desc, shape, tone) = subscription_crew_defaults(flavor);
        let label = status.map(|s| s.spec.label).unwrap_or(default_name);
        let hint = status.map(|s| s.spec.plan_hint).unwrap_or(default_desc);
        let installed = status.is_some_and(|s| s.binary_path.is_some());
        let auth_status = status
            .map(|s| s.auth_status)
            .unwrap_or(CliAuthStatus::NotDetected);
        let auth_material_detected = auth_status == CliAuthStatus::AuthMaterialDetected;
        let version = status.and_then(|s| s.version.clone());
        let install_cmd = status.map(|s| s.spec.install_hint).unwrap_or("");
        let login_cmd = status.map(|s| s.spec.login_cmd).unwrap_or("");

        let (badge_label, badge_tone) = if installed && auth_material_detected {
            ("Session detected", NvBadgeTone::Accent)
        } else if installed && auth_status == CliAuthStatus::ManagedByCli {
            ("Check sign-in in CLI", NvBadgeTone::Neutral)
        } else if installed {
            ("Installed · Sign in", NvBadgeTone::Warn)
        } else {
            ("Not installed", NvBadgeTone::Neutral)
        };

        let slug = format!("{flavor:?}").to_lowercase();
        let copy_cmd = if installed { login_cmd } else { install_cmd }.to_owned();
        let copy_cmd_for_click = copy_cmd.clone();

        let mut actions = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_shrink_0();

        if installed && !auth_material_detected && !login_cmd.is_empty() {
            let login_cmd_owned = login_cmd.to_owned();
            actions = actions.child(
                nv_button(
                    SharedString::from(format!("setup-login-{slug}")),
                    "Sign in",
                    NvButtonVariant::Secondary,
                    NvButtonSize::Sm,
                    None,
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.launch_cli_login(&login_cmd_owned);
                    cx.notify();
                })),
            );
        } else if !installed && !copy_cmd.is_empty() {
            actions = actions.child(
                nv_button(
                    SharedString::from(format!("setup-copy-{slug}")),
                    "Copy install",
                    NvButtonVariant::Ghost,
                    NvButtonSize::Sm,
                    Some(IconName::Copy),
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy_cmd_for_click.clone()));
                    this.state.toast_message = Some(format!("Copied `{copy_cmd_for_click}`"));
                    cx.notify();
                })),
            );
        }

        actions = actions.child(
            nv_button(
                SharedString::from(format!("setup-connect-{slug}")),
                if self.state.default_cli_flavor == Some(flavor) {
                    "Active for Crew"
                } else {
                    "Use with Crew"
                },
                if installed && auth_material_detected {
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
                this.state.complete_agent_setup_with_provider(flavor);
                cx.notify();
            })),
        );

        let mut meta_line = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(6.0))
            .child(nv_badge(
                badge_label,
                badge_tone,
                installed && auth_material_detected,
                t,
            ));

        if let Some(ver) = version {
            meta_line = meta_line.child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_3)
                    .child(ver),
            );
        } else if !copy_cmd.is_empty() {
            meta_line = meta_line.child(
                div()
                    .px(px(6.0))
                    .py(px(1.5))
                    .rounded(px(R_SM))
                    .bg(t.surface_2)
                    .text_size(px(11.0))
                    .text_color(t.text_2)
                    .child(copy_cmd),
            );
        }

        let row = div()
            .w_full()
            .px(px(16.0))
            .py(px(12.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(nv_agent_shape(shape, tone, 32.0, true))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child(label),
                                    )
                                    .child(
                                        Icon::new(IconName::SquareTerminal)
                                            .size(px(12.0))
                                            .text_color(t.text_3),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(TEXT_META))
                                    .line_height(relative(1.35))
                                    .text_color(t.text_3)
                                    .child(hint),
                            )
                            .child(meta_line),
                    ),
            )
            .child(actions);

        row.into_any_element()
    }
}
