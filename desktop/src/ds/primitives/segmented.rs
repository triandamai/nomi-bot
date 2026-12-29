use gpui::{div, prelude::*, px, Div, FontWeight, SharedString, Stateful};
use gpui_component::IconName;

use crate::ds::tokens::{NomiTokens, R_MD, R_SM, TEXT_META};

pub fn nv_segmented_track(t: &NomiTokens) -> Div {
    div()
        .p(px(3.0))
        .rounded(px(R_MD))
        .bg(t.bg)
        .border_1()
        .border_color(t.border)
        .flex()
        .items_center()
        .gap(px(3.0))
}

pub fn nv_segmented_option(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon: Option<IconName>,
    active: bool,
    t: &NomiTokens,
) -> Stateful<Div> {
    let mut d = div()
        .id(id.into())
        .flex_1()
        .min_w_0()
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(R_SM - 1.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .cursor_pointer()
        .border_1()
        .border_color(if active {
            t.border_strong
        } else {
            gpui::rgba(0x00000000).into()
        })
        .bg(if active {
            t.surface
        } else {
            gpui::rgba(0x00000000).into()
        })
        .when(!active, |el| el.hover(|s| s.bg(t.surface_hover)));

    if let Some(ic) = icon {
        d = d.child(
            gpui_component::Icon::new(ic)
                .size(px(13.0))
                .text_color(if active { t.text } else { t.text_3 }),
        );
    }

    d.child(
        div()
            .text_size(px(TEXT_META))
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(if active { t.text } else { t.text_3 })
            .whitespace_nowrap()
            .child(label.into()),
    )
}
