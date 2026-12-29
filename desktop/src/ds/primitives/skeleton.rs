use gpui::{div, prelude::*, px, Div};

use crate::ds::tokens::{NomiTokens, R_LG, R_PILL, R_XS};

pub fn nv_skeleton_line(width_pct: f32, height_px: f32, t: &NomiTokens) -> Div {
    div()
        .w(gpui::relative(width_pct))
        .h(px(height_px))
        .rounded(px(R_XS))
        .bg(t.surface_2)
}

#[allow(dead_code)]
pub fn nv_skeleton_circle(size_px: f32, t: &NomiTokens) -> Div {
    div()
        .w(px(size_px))
        .h(px(size_px))
        .flex_shrink_0()
        .rounded(px(R_PILL))
        .bg(t.surface_2)
}

#[allow(dead_code)]
pub fn nv_skeleton_card(t: &NomiTokens) -> Div {
    div()
        .w_full()
        .p(px(16.0))
        .rounded(px(R_LG))
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(nv_skeleton_line(0.40, 14.0, t))
        .child(nv_skeleton_line(0.92, 12.0, t))
        .child(nv_skeleton_line(0.72, 12.0, t))
}
