use gpui::{div, prelude::*, px, AnyElement, Div};

use crate::ds::tokens::{NomiTokens, TOPBAR_HEIGHT};

pub fn nv_top_bar(
    leading: AnyElement,
    trailing: AnyElement,
    bordered: bool,
    t: &NomiTokens,
) -> Div {
    div()
        .h(px(TOPBAR_HEIGHT))
        .w_full()
        .flex_shrink_0()
        .px(px(18.0))
        .when(bordered, |d| d.border_b_1().border_color(t.border))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(div().flex_1().min_w_0().flex().items_center().gap(px(10.0)).child(leading))
        .child(div().flex_shrink_0().flex().items_center().gap(px(8.0)).child(trailing))
}
