use gpui::{div, prelude::*, px, AnyElement, Div, FontWeight, SharedString};

use crate::ds::primitives::badge::{nv_badge, NvBadgeTone};
use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{NomiTokens, TEXT_KPI, TEXT_META, TEXT_TITLE};

pub fn nv_answer_card(
    eyebrow: impl Into<SharedString>,
    value: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    badge_label: impl Into<SharedString>,
    tone: NvBadgeTone,
    actions: Option<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let mut card = nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text_3)
                        .child(eyebrow.into()),
                )
                .child(nv_badge(badge_label, tone, true, t)),
        )
        .child(
            div()
                .text_size(px(TEXT_KPI))
                .font_weight(FontWeight::BOLD)
                .text_color(t.text)
                .child(value.into()),
        )
        .child(
            div()
                .text_size(px(TEXT_META))
                .text_color(t.text_2)
                .child(detail.into()),
        );

    if let Some(act) = actions {
        card = card.child(div().pt(px(6.0)).flex().items_center().gap(px(8.0)).child(act));
    }
    card
}

pub fn nv_data_table_card(
    title: impl Into<SharedString>,
    columns: &[String],
    rows: &[Vec<String>],
    truncated: bool,
    t: &NomiTokens,
) -> Div {
    let mut header = div()
        .w_full()
        .px(px(14.0))
        .py(px(8.0))
        .bg(t.rail)
        .border_b_1()
        .border_color(t.border)
        .flex()
        .items_center()
        .gap(px(12.0));
    for col in columns {
        header = header.child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_3)
                .truncate()
                .child(col.clone()),
        );
    }

    let mut body = div().w_full().flex().flex_col();
    for (ri, row) in rows.iter().enumerate() {
        let is_last = ri + 1 == rows.len();
        let mut tr = div()
            .w_full()
            .px(px(14.0))
            .py(px(9.0))
            .when(!is_last, |d| d.border_b_1().border_color(t.border))
            .flex()
            .items_center()
            .gap(px(12.0));
        for cell in row {
            tr = tr.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(TEXT_META))
                    .text_color(t.text_2)
                    .truncate()
                    .child(cell.clone()),
            );
        }
        body = body.child(tr);
    }

    nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(14.0))
                .py(px(11.0))
                .border_b_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(TEXT_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(title.into()),
                )
                .when(truncated, |d| {
                    d.child(nv_badge("Truncated", NvBadgeTone::Neutral, false, t))
                }),
        )
        .child(header)
        .child(body)
}
