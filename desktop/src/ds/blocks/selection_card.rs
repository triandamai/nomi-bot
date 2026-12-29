use gpui::{div, prelude::*, px, AnyElement, Div, FontWeight, SharedString};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::primitives::badge::{nv_badge, NvBadgeTone};
use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{CrewId, NomiTokens, TEXT_META, TEXT_TITLE};

pub struct SelectionItemView {
    pub name: String,
    pub detail: String,
    pub amount_label: String,
    pub numeric_amount: i64,
}

pub fn selection_running_total(items: &[SelectionItemView], checked: &[bool]) -> (usize, i64) {
    let mut count = 0usize;
    let mut total = 0i64;
    for (idx, item) in items.iter().enumerate() {
        if checked.get(idx).copied().unwrap_or(false) {
            count += 1;
            total += item.numeric_amount;
        }
    }
    (count, total)
}

pub fn nv_selection_card(
    crew: CrewId,
    question: impl Into<SharedString>,
    items_slot: Vec<AnyElement>,
    summary_text: impl Into<SharedString>,
    confirmed: bool,
    confirm_btn: Option<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let mut rows = div().flex().flex_col();
    for row in items_slot {
        rows = rows.child(row);
    }

    nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(16.0))
                .py(px(13.0))
                .border_b_1()
                .border_color(t.border)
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
                .when(confirmed, |d| {
                    d.child(nv_badge("Confirmed", NvBadgeTone::Accent, true, t))
                }),
        )
        .child(rows)
        .child(
            div()
                .px(px(16.0))
                .py(px(11.0))
                .bg(t.rail)
                .border_t_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text_2)
                        .child(summary_text.into()),
                )
                .when_some(confirm_btn, |d, btn| d.child(btn)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_total_sums_checked_items_only() {
        let items = vec![
            SelectionItemView { name: "A".into(), detail: "".into(), amount_label: "10".into(), numeric_amount: 10 },
            SelectionItemView { name: "B".into(), detail: "".into(), amount_label: "25".into(), numeric_amount: 25 },
            SelectionItemView { name: "C".into(), detail: "".into(), amount_label: "40".into(), numeric_amount: 40 },
        ];
        assert_eq!(selection_running_total(&items, &[true, false, true]), (2, 50));
        assert_eq!(selection_running_total(&items, &[false, false, false]), (0, 0));
    }
}
