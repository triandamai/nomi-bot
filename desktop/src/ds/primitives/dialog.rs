use gpui::{div, prelude::*, px, rgba, AnyElement, Div, FontWeight, SharedString};

use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{NomiTokens, TEXT_META, TEXT_TITLE};

pub fn nv_dialog_overlay(
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    width_px: f32,
    body: AnyElement,
    footer: Option<AnyElement>,
    close_btn: AnyElement,
    t: &NomiTokens,
) -> Div {
    div()
        .absolute()
        .inset_0()
        .bg(rgba(0x00000080))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .child(
            nv_card(NvCardElevation::Floating, NvCardPadding::None, t)
                .w(px(width_px))
                .max_w_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(14.0))
                        .border_b_1()
                        .border_color(t.border)
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(TEXT_TITLE))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child(title.into()),
                                )
                                .when_some(subtitle, |d, sub| {
                                    d.child(
                                        div()
                                            .text_size(px(TEXT_META))
                                            .text_color(t.text_3)
                                            .child(sub),
                                    )
                                }),
                        )
                        .child(close_btn),
                )
                .child(div().p(px(18.0)).child(body))
                .when_some(footer, |d, f| {
                    d.child(
                        div()
                            .px(px(18.0))
                            .py(px(12.0))
                            .bg(t.rail)
                            .border_t_1()
                            .border_color(t.border)
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .child(f),
                    )
                }),
        )
}
