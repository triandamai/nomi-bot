use gpui::{div, prelude::*, px, relative, AnyElement, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::primitives::badge::{nv_badge, NvBadgeTone};
use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{CrewId, NomiTokens, R_MD, R_SM, TEXT_CONTROL, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactViewTab {
    Preview,
    Code,
}

#[allow(clippy::too_many_arguments)]
pub fn nv_artifact_preview_card(
    title: impl Into<SharedString>,
    badge: impl Into<SharedString>,
    headline: impl Into<SharedString>,
    subline: impl Into<SharedString>,
    code: impl Into<SharedString>,
    active_tab: ArtifactViewTab,
    tabs_slot: AnyElement,
    cta_btn: Option<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let body = match active_tab {
        ArtifactViewTab::Preview => div()
            .w_full()
            .flex_shrink_0()
            .p(px(16.0))
            .bg(t.bg)
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .rounded(px(R_MD))
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.border_strong)
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(nv_badge(badge, NvBadgeTone::Accent, true, t))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_3)
                                    .child("Preview"),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::BOLD)
                            .line_height(relative(1.35))
                            .text_color(t.text)
                            .child(headline.into()),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(px(TEXT_CONTROL))
                            .line_height(relative(1.5))
                            .text_color(t.text_2)
                            .child(subline.into()),
                    )
                    .when_some(cta_btn, |d, btn| {
                        d.child(
                            div()
                                .w_full()
                                .pt(px(4.0))
                                .flex()
                                .items_center()
                                .justify_start()
                                .child(btn),
                        )
                    }),
            ),
        ArtifactViewTab::Code => div()
            .w_full()
            .flex_shrink_0()
            .p(px(14.0))
            .bg(t.bg)
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .p(px(12.0))
                    .rounded(px(R_SM))
                    .bg(t.rail)
                    .border_1()
                    .border_color(t.border)
                    .text_size(px(TEXT_META))
                    .line_height(relative(1.55))
                    .text_color(t.text_2)
                    .child(code.into()),
            ),
    };

    nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .px(px(14.0))
                .py(px(9.0))
                .bg(t.rail)
                .border_b_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .child(
                            Icon::new(IconName::LayoutDashboard)
                                .size(px(13.5))
                                .flex_shrink_0()
                                .text_color(t.text_3),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(TEXT_CONTROL))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text)
                                .truncate()
                                .child(title.into()),
                        ),
                )
                .child(div().flex_shrink_0().child(tabs_slot)),
        )
        .child(body)
}

pub fn nv_project_launch_card(
    title: impl Into<SharedString>,
    status: impl Into<SharedString>,
    url: impl Into<SharedString>,
    action_btn: AnyElement,
    t: &NomiTokens,
) -> Div {
    let _ = (IconName::ExternalLink, R_MD);
    nv_card(NvCardElevation::Flat, NvCardPadding::Sm, t)
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_w_0()
                .child(nv_mascot(CrewId::Koda, 24.0))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            div()
                                .text_size(px(TEXT_CONTROL))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text)
                                .truncate()
                                .child(title.into()),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_3)
                                .truncate()
                                .child(format!("{} · {}", status.into(), url.into())),
                        ),
                ),
        )
        .child(action_btn)
}
