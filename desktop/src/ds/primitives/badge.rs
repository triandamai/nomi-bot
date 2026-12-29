use gpui::{div, prelude::*, px, Div, FontWeight, SharedString};

use crate::ds::tokens::{NomiTokens, R_PILL, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvBadgeTone {
    Neutral,
    Accent,
    Warn,
    Danger,
    Violet,
}

pub fn nv_badge(
    label: impl Into<SharedString>,
    tone: NvBadgeTone,
    dot: bool,
    t: &NomiTokens,
) -> Div {
    let (bg, fg) = match tone {
        NvBadgeTone::Neutral => (t.surface_2, t.text_2),
        NvBadgeTone::Accent => (t.accent_soft, t.accent_text),
        NvBadgeTone::Warn => (t.warn_badge_bg, t.warn_badge_ink),
        NvBadgeTone::Danger => (t.danger_soft, t.danger),
        NvBadgeTone::Violet => (t.violet_soft, t.violet),
    };

    div()
        .flex_shrink_0()
        .h(px(22.0))
        .px(px(8.0))
        .rounded(px(R_PILL))
        .bg(bg)
        .flex()
        .items_center()
        .gap(px(5.0))
        .when(dot, |d| {
            d.child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(fg))
        })
        .child(
            div()
                .text_size(px(TEXT_META))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(fg)
                .whitespace_nowrap()
                .child(label.into()),
        )
}
