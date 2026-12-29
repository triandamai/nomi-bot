use gpui::{div, prelude::*, px, ClipboardItem, Context, FontWeight, IntoElement, SharedString};
use gpui_component::scroll::ScrollableElement;
use gpui_component::IconName;
use nomibot_core::Command;

use crate::ds::blocks::{nv_setting_row, nv_state_banner, NvStateKind};
use crate::ds::primitives::{
    nv_badge, nv_button, nv_card, NvBadgeTone, NvButtonSize, NvButtonVariant, NvCardElevation,
    NvCardPadding,
};
use crate::ds::shells::nv_top_bar;
use crate::ds::tokens::{NomiTokens, TEXT_KPI, TEXT_META};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_host_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let host = self.state.host_status.clone();
        let foundation = self.state.foundation.status();
        let addr_url = foundation.server_url.clone();
        let addr_copy = addr_url.clone();
        let sync_label = if foundation.online {
            "Synced"
        } else if foundation.signed_in {
            "Offline"
        } else {
            "Local only"
        };
        let sync_tone = if foundation.online {
            NvBadgeTone::Accent
        } else {
            NvBadgeTone::Neutral
        };

        let topbar = nv_top_bar(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child("Server & Worker")
                .into_any_element(),
            nv_badge(sync_label, sync_tone, true, &t).into_any_element(),
            true,
            &t,
        );

        let gateway_card = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t)
            .child(nv_setting_row(
                "Foundation Server",
                Some(
                    format!(
                        "{addr_url} · {} unsent · {} issues",
                        foundation.unsent, foundation.problems
                    )
                    .into(),
                ),
                nv_button(
                    "host-copy-url",
                    "Copy URL",
                    NvButtonVariant::Secondary,
                    NvButtonSize::Sm,
                    Some(IconName::Copy),
                    None,
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(addr_copy.clone()));
                    this.state.toast_message = Some("Copied server URL".into());
                    cx.notify();
                }))
                .into_any_element(),
                false,
                &t,
            ))
            .child(nv_setting_row(
                "Local Runtime Worker",
                Some(
                    format!(
                        "{} local CLI runtimes detected",
                        foundation.detected_runtimes
                    )
                    .into(),
                ),
                nv_badge(
                    if foundation.worker_running {
                        "Running"
                    } else {
                        "Standby"
                    },
                    if foundation.worker_running {
                        NvBadgeTone::Accent
                    } else {
                        NvBadgeTone::Neutral
                    },
                    true,
                    &t,
                )
                .into_any_element(),
                true,
                &t,
            ));

        let pairing_code = host.as_ref().and_then(|h| h.active_pairing_code.clone());
        let pair_card = if let Some(code) = pairing_code {
            let code_copy = code.clone();
            nv_card(NvCardElevation::Flat, NvCardPadding::Md, &t)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_3)
                                .child("Active pairing code"),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_KPI + 4.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(t.accent_text)
                                .child(code),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .text_color(t.text_3)
                                .child("Enter this code in the NomiBot iOS or Android remote app."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            nv_button(
                                "pair-copy",
                                "Copy",
                                NvButtonVariant::Secondary,
                                NvButtonSize::Sm,
                                Some(IconName::Copy),
                                None,
                                &t,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(code_copy.clone()));
                                this.state.toast_message = Some("Copied pairing code".into());
                                cx.notify();
                            })),
                        )
                        .child(
                            nv_button(
                                "pair-new",
                                "New Code",
                                NvButtonVariant::Primary,
                                NvButtonSize::Sm,
                                None,
                                None,
                                &t,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                let _ = this.state.dispatch(Command::GeneratePairingToken {
                                    label: Some("Mobile".into()),
                                });
                                cx.notify();
                            })),
                        ),
                )
        } else {
            nv_card(NvCardElevation::Flat, NvCardPadding::None, &t).child(nv_setting_row(
                "Pair a mobile device",
                Some("Generate a one-time code for iOS or Android remote control.".into()),
                nv_button(
                    "pair-gen",
                    "Generate Code",
                    NvButtonVariant::Primary,
                    NvButtonSize::Sm,
                    None,
                    None,
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let _ = this.state.dispatch(Command::GeneratePairingToken {
                        label: Some("Mobile".into()),
                    });
                    cx.notify();
                }))
                .into_any_element(),
                true,
                &t,
            ))
        };

        let devices = host.map(|h| h.paired_devices).unwrap_or_default();
        let mut body = div()
            .w_full()
            .max_w(px(860.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(gateway_card)
            .child(pair_card)
            .child(
                div()
                    .text_size(px(TEXT_META))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_3)
                    .child(format!("Paired devices ({})", devices.len())),
            );

        if devices.is_empty() {
            body = body.child(nv_state_banner(
                NvStateKind::Empty,
                "No devices paired",
                Some("Once a phone connects using your pairing code, manage or revoke it here.".into()),
                None,
                &t,
            ));
        } else {
            let mut list = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t).overflow_hidden();
            let last = devices.len().saturating_sub(1);
            for (i, dev) in devices.into_iter().enumerate() {
                let did = dev.id.clone();
                list = list.child(nv_setting_row(
                    dev.name,
                    Some(dev.platform.into()),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(if dev.revoked {
                            nv_badge("Revoked", NvBadgeTone::Danger, true, &t)
                        } else {
                            nv_badge("Active", NvBadgeTone::Accent, true, &t)
                        })
                        .when(!dev.revoked, |d| {
                            d.child(
                                nv_button(
                                    SharedString::from(format!("rev-d-{did}")),
                                    "Revoke",
                                    NvButtonVariant::Ghost,
                                    NvButtonSize::Sm,
                                    None,
                                    None,
                                    &t,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let _ = this.state.dispatch(Command::RevokePairedDevice {
                                        device_id: did.clone(),
                                    });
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
