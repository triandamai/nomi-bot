use gpui::{div, prelude::*, Div, IntoElement, ScrollHandle, SharedString};
use gpui_component::scroll::ScrollableElement;

pub fn nv_scroll_y(
    id: impl Into<SharedString>,
    handle: &ScrollHandle,
    content: impl IntoElement,
) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .w_full()
        .relative()
        .child(
            div()
                .id(id.into())
                .size_full()
                .overflow_y_scroll()
                .track_scroll(handle)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(content),
                ),
        )
        .vertical_scrollbar(handle)
}

pub fn nv_scroll_y_stretch(
    id: impl Into<SharedString>,
    handle: &ScrollHandle,
    content: impl IntoElement,
) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .w_full()
        .relative()
        .child(
            div()
                .id(id.into())
                .size_full()
                .overflow_y_scroll()
                .track_scroll(handle)
                .child(div().w_full().flex().flex_col().child(content)),
        )
        .vertical_scrollbar(handle)
}
