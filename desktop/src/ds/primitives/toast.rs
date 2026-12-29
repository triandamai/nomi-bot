use gpui::{div, prelude::*, px, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::tokens::{NomiTokens, R_LG, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvToastKind {
    Success,
    Warning,
    #[allow(dead_code)]
    Error,
}

pub fn nv_toast(
    message: impl Into<SharedString>,
    kind: NvToastKind,
    t: &NomiTokens,
) -> Div {
    let (icon, fg, border) = match kind {
        NvToastKind::Success => (IconName::CircleCheck, t.accent_text, t.accent_soft),
        NvToastKind::Warning => (IconName::TriangleAlert, t.warn, t.warn_soft),
        NvToastKind::Error => (IconName::CircleX, t.danger, t.danger_soft),
    };

    div()
        .px(px(14.0))
        .py(px(10.0))
        .rounded(px(R_LG))
        .bg(t.elevated)
        .border_1()
        .border_color(border)
        .shadow_lg()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(Icon::new(icon).size(px(15.0)).text_color(fg))
        .child(
            div()
                .text_size(px(TEXT_META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text)
                .child(message.into()),
        )
}
