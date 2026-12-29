use gpui::{div, prelude::*, px, relative, AnyElement, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::primitives::badge::{nv_badge, NvBadgeTone};
use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{CrewId, NomiTokens, R_MD, TEXT_CONTROL, TEXT_META, TEXT_TITLE};

pub struct BoundaryAltView {
    pub crew: CrewId,
    pub title: String,
    pub detail: String,
}

#[allow(clippy::too_many_arguments)]
pub fn nv_reminder_action_card(
    title: impl Into<SharedString>,
    due_at: impl Into<SharedString>,
    recurrence: Option<&'static str>,
    notes: Option<SharedString>,
    done: bool,
    actions: Option<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let mut card = nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .p(px(16.0))
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(32.0))
                        .h(px(32.0))
                        .flex_shrink_0()
                        .rounded(px(R_MD))
                        .bg(if done { t.accent_soft } else { t.surface_2 })
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(if done {
                                IconName::Check
                            } else {
                                IconName::Bell
                            })
                            .size(px(15.0))
                            .text_color(if done { t.accent_text } else { t.text_2 }),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(TEXT_TITLE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if done { t.text_3 } else { t.text })
                                .child(title.into()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(
                                            Icon::new(IconName::Calendar)
                                                .size(px(12.0))
                                                .text_color(t.text_3),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(TEXT_META))
                                                .text_color(t.text_2)
                                                .child(due_at.into()),
                                        ),
                                )
                                .when_some(recurrence, |d, r| {
                                    d.child(nv_badge(r, NvBadgeTone::Neutral, false, t))
                                }),
                        )
                        .when_some(notes, |d, n| {
                            d.child(
                                div()
                                    .text_size(px(TEXT_META))
                                    .line_height(relative(1.45))
                                    .text_color(t.text_3)
                                    .child(n),
                            )
                        }),
                ),
        );

    if let Some(a) = actions {
        card = card.child(
            div()
                .px(px(16.0))
                .py(px(10.0))
                .bg(t.rail)
                .border_t_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .child(a),
        );
    }
    card
}

pub fn nv_connect_action_card(
    service: impl Into<SharedString>,
    reason: impl Into<SharedString>,
    scopes: &[&str],
    action_btn: AnyElement,
    t: &NomiTokens,
) -> Div {
    let mut scope_row = div().flex().flex_wrap().gap(px(6.0));
    for s in scopes {
        scope_row = scope_row.child(nv_badge((*s).to_owned(), NvBadgeTone::Neutral, false, t));
    }

    nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .p(px(16.0))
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
                                .w(px(30.0))
                                .h(px(30.0))
                                .rounded(px(R_MD))
                                .bg(t.accent_soft)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    Icon::new(IconName::Settings2)
                                        .size(px(14.0))
                                        .text_color(t.accent_text),
                                ),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(TEXT_TITLE))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child(service.into()),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_META))
                                        .text_color(t.text_3)
                                        .child(reason.into()),
                                ),
                        ),
                )
                .when(!scopes.is_empty(), |d| d.child(scope_row)),
        )
        .child(
            div()
                .px(px(16.0))
                .py(px(10.0))
                .bg(t.rail)
                .border_t_1()
                .border_color(t.border)
                .flex()
                .justify_end()
                .child(action_btn),
        )
}

pub fn nv_boundary_action_card(
    title: impl Into<SharedString>,
    reason: impl Into<SharedString>,
    alternatives: &[BoundaryAltView],
    t: &NomiTokens,
) -> Div {
    let mut alts = div().flex().flex_col().gap(px(6.0));
    for alt in alternatives {
        alts = alts.child(
            div()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(R_MD))
                .bg(t.bg)
                .border_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(9.0))
                        .min_w_0()
                        .child(nv_mascot(alt.crew, 20.0))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(TEXT_CONTROL))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text)
                                        .child(alt.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text_3)
                                        .truncate()
                                        .child(alt.detail.clone()),
                                ),
                        ),
                )
                .child(Icon::new(IconName::ArrowRight).size(px(13.0)).text_color(t.text_3)),
        );
    }

    nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(Icon::new(IconName::Info).size(px(15.0)).text_color(t.text_2))
                .child(
                    div()
                        .text_size(px(TEXT_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(title.into()),
                ),
        )
        .child(
            div()
                .text_size(px(TEXT_META))
                .line_height(relative(1.5))
                .text_color(t.text_2)
                .child(reason.into()),
        )
        .when(!alternatives.is_empty(), |d| d.child(alts))
}

pub fn nv_link_action_card(
    host: impl Into<SharedString>,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    t: &NomiTokens,
) -> Div {
    nv_card(NvCardElevation::Flat, NvCardPadding::Sm, t)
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
                .gap(px(3.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(Icon::new(IconName::Globe).size(px(12.0)).text_color(t.text_3))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_3)
                                .child(host.into()),
                        ),
                )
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
                        .text_size(px(TEXT_META))
                        .text_color(t.text_2)
                        .truncate()
                        .child(description.into()),
                ),
        )
        .child(
            Icon::new(IconName::ExternalLink)
                .size(px(14.0))
                .flex_shrink_0()
                .text_color(t.text_3),
        )
}
