use gpui::{div, prelude::*, px, AnyElement, Div};

use crate::ds::tokens::{NomiTokens, RAIL_WIDTH, R_LG, SHELL_INSET, SPINE_WIDTH};

pub fn nv_app_shell(
    spine: AnyElement,
    rail: Option<AnyElement>,
    stage: AnyElement,
    inspector: Option<AnyElement>,
    // A stage that brings its own panels is not put in another one.
    framed: bool,
    t: &NomiTokens,
) -> Div {
    let has_rail = rail.is_some();

    div()
        .flex_1()
        .min_h_0()
        .w_full()
        .bg(t.rail)
        .flex()
        .flex_row()
        .overflow_hidden()
        .child(
            div()
                .w(px(SPINE_WIDTH))
                .flex_shrink_0()
                .h_full()
                .bg(t.rail)
                .border_r_1()
                .border_color(t.border)
                .flex()
                .flex_col()
                .items_center()
                .justify_between()
                .py(px(10.0))
                .child(spine),
        )
        .when_some(rail, |d, r| {
            d.child(
                div()
                    .w(px(RAIL_WIDTH))
                    .flex_shrink_0()
                    .h_full()
                    .bg(t.rail)
                    .flex()
                    .flex_col()
                    .py(px(SHELL_INSET))
                    .pr(px(6.0))
                    .child(r),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .py(px(SHELL_INSET))
                .pr(px(SHELL_INSET))
                .when(!has_rail, |d| d.pl(px(SHELL_INSET)))
                .flex()
                .flex_row()
                .gap(px(SHELL_INSET))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .h_full()
                        .when(framed, |d| {
                            d.rounded(px(R_LG))
                                .bg(t.bg)
                                .border_1()
                                .border_color(t.border)
                                .shadow_sm()
                                .overflow_hidden()
                        })
                        .flex()
                        .flex_col()
                        .child(stage),
                )
                .when_some(inspector, |d, insp| {
                    d.child(
                        div()
                            .w(px(310.0))
                            .flex_shrink_0()
                            .min_h_0()
                            .h_full()
                            .rounded(px(R_LG))
                            .bg(t.bg)
                            .border_1()
                            .border_color(t.border)
                            .shadow_sm()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(insp),
                    )
                }),
        )
}
