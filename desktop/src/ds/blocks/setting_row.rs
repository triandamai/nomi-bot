use gpui::{div, prelude::*, px, AnyElement, Div, FontWeight, SharedString};

use crate::ds::tokens::{NomiTokens, TEXT_CONTROL, TEXT_META};

pub fn nv_setting_row(
    title: impl Into<SharedString>,
    hint: Option<SharedString>,
    control: AnyElement,
    last: bool,
    t: &NomiTokens,
) -> Div {
    div()
        .w_full()
        .px(px(16.0))
        .py(px(14.0))
        .when(!last, |d| d.border_b_1().border_color(t.border))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(TEXT_CONTROL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(title.into()),
                )
                .when_some(hint, |d, h| {
                    d.child(
                        div()
                            .text_size(px(TEXT_META))
                            .text_color(t.text_3)
                            .child(h),
                    )
                }),
        )
        .child(div().flex_shrink_0().child(control))
}
