use gpui::{div, prelude::*, px, Div, FontWeight, SharedString, Stateful};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::tokens::{CrewId, NomiTokens, R_PILL, TEXT_META};

pub fn nv_starter_chip(
    id: impl Into<SharedString>,
    crew: CrewId,
    label: impl Into<SharedString>,
    t: &NomiTokens,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(R_PILL))
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .hover(|s| s.bg(t.surface_hover).border_color(t.border_strong))
        .cursor_pointer()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(7.0))
        .child(nv_mascot(crew, 16.0))
        .child(
            div()
                .text_size(px(TEXT_META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_2)
                .whitespace_nowrap()
                .child(label.into()),
        )
}
