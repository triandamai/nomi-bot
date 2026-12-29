use gpui::{div, prelude::*, px, rgba, AnyElement, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{NomiTokens, R_XS, TEXT_META};

pub fn nv_command_palette(
    input_el: AnyElement,
    close_btn: AnyElement,
    results_el: AnyElement,
    t: &NomiTokens,
) -> Div {
    div()
        .absolute()
        .inset_0()
        .bg(rgba(0x00000075))
        .flex()
        .items_start()
        .justify_center()
        .pt(px(96.0))
        .px(px(20.0))
        .child(
            nv_card(NvCardElevation::Floating, NvCardPadding::None, t)
                .w(px(560.0))
                .max_w_full()
                .max_h(px(480.0))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(10.0))
                        .border_b_1()
                        .border_color(t.border)
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            Icon::new(IconName::Search)
                                .size(px(15.0))
                                .flex_shrink_0()
                                .text_color(t.text_3),
                        )
                        .child(div().flex_1().min_w_0().child(input_el))
                        .child(close_btn),
                )
                .child(div().flex_1().min_h_0().overflow_hidden().child(results_el))
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(8.0))
                        .bg(t.rail)
                        .border_t_1()
                        .border_color(t.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_3)
                                .child("Jump to crew, rooms, pages, or /ds components"),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(R_XS))
                                .bg(t.surface_2)
                                .border_1()
                                .border_color(t.border)
                                .text_size(px(10.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_2)
                                .child(SharedString::from("Esc")),
                        ),
                ),
        )
}

pub fn nv_command_group_label(label: impl Into<SharedString>, t: &NomiTokens) -> Div {
    div()
        .px(px(12.0))
        .pt(px(10.0))
        .pb(px(4.0))
        .text_size(px(TEXT_META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_3)
        .child(label.into())
}
