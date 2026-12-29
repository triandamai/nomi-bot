use gpui::{div, prelude::*, px, Div, FontWeight, SharedString, Stateful};

use crate::ds::tokens::{NomiTokens, R_PILL, TEXT_META};

pub fn nv_choice_chip(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    count: Option<usize>,
    active: bool,
    t: &NomiTokens,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .h(px(30.0))
        .px(px(12.0))
        .rounded(px(R_PILL))
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .border_1()
        .border_color(if active { t.border_strong } else { t.border })
        .bg(if active { t.surface_2 } else { t.surface })
        .hover(|s| s.bg(t.surface_hover).border_color(t.border_strong))
        .child(
            div()
                .text_size(px(TEXT_META))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if active { t.text } else { t.text_2 })
                .whitespace_nowrap()
                .child(label.into()),
        )
        .when_some(count, |d, c| {
            d.child(
                div()
                    .text_size(px(11.0))
                    .text_color(if active { t.text_2 } else { t.text_3 })
                    .child(c.to_string()),
            )
        })
}
