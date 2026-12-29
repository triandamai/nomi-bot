use gpui::{div, prelude::*, px, relative, AnyElement, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::primitives::skeleton::nv_skeleton_line;
use crate::ds::tokens::{CrewId, NomiTokens, R_LG, TEXT_BODY, TEXT_CONTROL, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvStateKind {
    Empty,
    Loading,
    Offline,
    Error,
    Cost,
}

pub fn nv_state_banner(
    kind: NvStateKind,
    title: impl Into<SharedString>,
    detail: Option<SharedString>,
    action: Option<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let title_str = title.into();
    match kind {
        NvStateKind::Empty => div()
            .w_full()
            .flex_shrink_0()
            .px(px(20.0))
            .py(px(28.0))
            .rounded(px(R_LG))
            .bg(t.surface)
            .border_1()
            .border_color(t.border_strong)
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .child(nv_mascot(CrewId::Nomi, 32.0))
            .child(
                div()
                    .text_size(px(TEXT_BODY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(title_str),
            )
            .when_some(detail, |d, det| {
                d.child(
                    div()
                        .max_w(px(400.0))
                        .text_size(px(TEXT_META))
                        .line_height(relative(1.5))
                        .text_color(t.text_2)
                        .text_center()
                        .child(det),
                )
            })
            .when_some(action, |d, a| d.child(div().pt(px(4.0)).child(a))),
        NvStateKind::Loading => div()
            .w_full()
            .flex_shrink_0()
            .p(px(16.0))
            .rounded(px(R_LG))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(nv_skeleton_line(0.38, 14.0, t))
            .child(nv_skeleton_line(0.92, 12.0, t))
            .child(nv_skeleton_line(0.76, 12.0, t)),
        NvStateKind::Offline | NvStateKind::Error | NvStateKind::Cost => {
            let (bg, border, fg, icon) = match kind {
                NvStateKind::Offline => (t.warn_soft, t.warn, t.warn, IconName::TriangleAlert),
                NvStateKind::Error => (t.danger_soft, t.danger, t.danger, IconName::CircleX),
                NvStateKind::Cost => (t.accent_soft, t.accent, t.accent_text, IconName::Info),
                _ => unreachable!(),
            };
            div()
                .w_full()
                .flex_shrink_0()
                .px(px(14.0))
                .py(px(11.0))
                .rounded(px(12.0))
                .bg(bg)
                .border_1()
                .border_color(border)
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
                                        .child(title_str),
                                )
                                .when_some(detail, |d, det| {
                                    d.child(
                                        div()
                                            .text_size(px(TEXT_META))
                                            .text_color(t.text_2)
                                            .child(det),
                                    )
                                }),
                        ),
                )
                .when_some(action, |d, a| d.child(a))
        }
    }
}
