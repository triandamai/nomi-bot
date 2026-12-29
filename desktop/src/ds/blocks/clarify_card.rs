use gpui::{div, prelude::*, px, relative, AnyElement, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::primitives::badge::{nv_badge, NvBadgeTone};
use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{CrewId, NomiTokens, R_MD, TEXT_CONTROL, TEXT_META, TEXT_TITLE};

pub struct DecisionOptionView {
    pub title: String,
    pub summary: String,
    pub pros: Vec<String>,
    pub cons: Vec<String>,
    pub recommended: bool,
}

pub fn nv_clarify_card(
    crew: CrewId,
    question: impl Into<SharedString>,
    detail: Option<SharedString>,
    answered: bool,
    options_row: AnyElement,
    t: &NomiTokens,
) -> Div {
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
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .min_w_0()
                                .child(nv_mascot(crew, 24.0))
                                .child(
                                    div()
                                        .text_size(px(TEXT_TITLE))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child(question.into()),
                                ),
                        )
                        .child(if answered {
                            nv_badge("Answered", NvBadgeTone::Accent, true, t)
                        } else {
                            nv_badge("Needs input", NvBadgeTone::Warn, true, t)
                        }),
                )
                .when_some(detail, |d, det| {
                    d.child(
                        div()
                            .text_size(px(TEXT_META))
                            .text_color(t.text_3)
                            .child(det),
                    )
                })
                .child(options_row),
        )
}

pub fn nv_decision_card(
    crew: CrewId,
    title: impl Into<SharedString>,
    option_cards: Vec<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let mut grid = div().w_full().flex().flex_wrap().gap(px(10.0));
    for card in option_cards {
        grid = grid.child(card);
    }

    nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(nv_mascot(crew, 24.0))
                .child(
                    div()
                        .text_size(px(TEXT_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(title.into()),
                ),
        )
        .child(grid)
}

pub fn nv_decision_option_box(
    opt: &DecisionOptionView,
    selected: bool,
    pick_btn: AnyElement,
    t: &NomiTokens,
) -> Div {
    let mut box_el = div()
        .flex_1()
        .min_w(px(220.0))
        .p(px(12.0))
        .rounded(px(R_MD))
        .bg(t.bg)
        .border_1()
        .border_color(if selected { t.accent } else { t.border })
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(TEXT_CONTROL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(opt.title.clone()),
                )
                .when(opt.recommended, |d| {
                    d.child(nv_badge("Recommended", NvBadgeTone::Accent, false, t))
                }),
        )
        .child(
            div()
                .text_size(px(TEXT_META))
                .line_height(relative(1.45))
                .text_color(t.text_2)
                .child(opt.summary.clone()),
        );

    for pro in &opt.pros {
        box_el = box_el.child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(Icon::new(IconName::Plus).size(px(11.0)).text_color(t.accent_text))
                .child(div().text_size(px(11.5)).text_color(t.text_2).child(pro.clone())),
        );
    }
    for con in &opt.cons {
        box_el = box_el.child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(Icon::new(IconName::Minus).size(px(11.0)).text_color(t.danger))
                .child(div().text_size(px(11.5)).text_color(t.text_3).child(con.clone())),
        );
    }

    box_el.child(div().pt(px(4.0)).flex().justify_end().child(pick_btn))
}
