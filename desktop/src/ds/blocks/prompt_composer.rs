use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, Div,
};

use crate::ds::tokens::{NomiTokens, R_XL};

pub fn nv_prompt_composer(
    active: bool,
    header_slot: Option<AnyElement>,
    input_el: AnyElement,
    toolbar_left: AnyElement,
    toolbar_right: AnyElement,
    hero: bool,
    t: &NomiTokens,
) -> Div {
    let rim = if active {
        linear_gradient(
            135.0,
            linear_color_stop(t.aura_3, 0.0),
            linear_color_stop(t.aura_4, 1.0),
        )
    } else {
        linear_gradient(
            135.0,
            linear_color_stop(t.aura_1, 0.0),
            linear_color_stop(t.aura_4, 1.0),
        )
    };

    div()
        .w_full()
        .p(px(1.5))
        .rounded(px(R_XL))
        .bg(rim)
        .shadow_lg()
        .child(
            div()
                .w_full()
                .rounded(px(R_XL - 1.5))
                .bg(t.surface)
                .px(px(14.0))
                .pt(px(if hero { 16.0 } else { 10.0 }))
                .pb(px(11.0))
                .flex()
                .flex_col()
                .gap(px(if hero { 18.0 } else { 8.0 }))
                .when_some(header_slot, |d, h| d.child(h))
                .child(div().w_full().min_w_0().child(input_el))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(toolbar_left)
                        .child(toolbar_right),
                ),
        )
}
