use gpui::{div, prelude::*, px, AnyElement, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::tokens::{NomiTokens, R_LG, R_PILL, TEXT_CONTROL, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum NvRunStateKind {
    Stopped,
    Failed,
    Pending,
}

pub fn nv_summary_divider(label: impl Into<SharedString>, t: &NomiTokens) -> Div {
    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(12.0))
        .py(px(4.0))
        .child(div().flex_1().h(px(1.0)).bg(t.border))
        .child(
            div()
                .px(px(10.0))
                .py(px(4.0))
                .rounded(px(R_PILL))
                .bg(t.surface)
                .border_1()
                .border_color(t.border)
                .text_size(px(TEXT_META))
                .text_color(t.text_3)
                .child(label.into()),
        )
        .child(div().flex_1().h(px(1.0)).bg(t.border))
}

#[allow(dead_code)]
pub fn nv_run_state_banner(
    kind: NvRunStateKind,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    action: Option<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let (icon, fg, bg) = match kind {
        NvRunStateKind::Stopped => (IconName::TriangleAlert, t.warn, t.warn_soft),
        NvRunStateKind::Failed => (IconName::CircleX, t.danger, t.danger_soft),
        NvRunStateKind::Pending => (IconName::LoaderCircle, t.info, t.info_soft),
    };

    div()
        .w_full()
        .flex_shrink_0()
        .px(px(14.0))
        .py(px(12.0))
        .rounded(px(R_LG))
        .bg(bg)
        .border_1()
        .border_color(t.border)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_w_0()
                .child(Icon::new(icon).size(px(15.0)).flex_shrink_0().text_color(fg))
                .child(
                    div()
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
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .text_color(t.text_2)
                                .child(body.into()),
                        ),
                ),
        )
        .when_some(action, |d, a| d.child(a))
}
