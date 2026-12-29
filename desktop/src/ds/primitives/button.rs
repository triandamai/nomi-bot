use gpui::{div, prelude::*, px, Div, FontWeight, Hsla, SharedString, Stateful};
use gpui_component::{Icon, IconName};

use crate::ds::tokens::{NomiTokens, R_SM, TEXT_BODY, TEXT_CONTROL, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvButtonSize {
    Sm,
    Md,
    #[allow(dead_code)]
    Lg,
}

pub fn nv_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    variant: NvButtonVariant,
    size: NvButtonSize,
    leading_icon: Option<IconName>,
    trailing_icon: Option<IconName>,
    t: &NomiTokens,
) -> Stateful<Div> {
    let label_str = label.into();
    let (h, px_pad, text_size, icon_size) = match size {
        NvButtonSize::Sm => (30.0, 10.0, TEXT_META, 13.0),
        NvButtonSize::Md => (34.0, 13.0, TEXT_CONTROL, 14.0),
        NvButtonSize::Lg => (44.0, 16.0, TEXT_BODY, 15.0),
    };

    let (bg, border, fg, hover_bg) = match variant {
        NvButtonVariant::Primary => (
            t.accent,
            t.accent,
            t.accent_ink,
            Hsla {
                l: (t.accent.l + if t.dark { 0.04 } else { -0.04 }).clamp(0.0, 1.0),
                ..t.accent
            },
        ),
        NvButtonVariant::Secondary => (t.surface, t.border, t.text, t.surface_hover),
        NvButtonVariant::Ghost => (
            gpui::rgba(0x00000000).into(),
            gpui::rgba(0x00000000).into(),
            t.text_2,
            t.surface_hover,
        ),
        NvButtonVariant::Danger => (t.danger_soft, t.danger_soft, t.danger, t.danger_soft),
    };

    let icon_only = label_str.is_empty();

    let mut el = div()
        .id(id.into())
        .h(px(h))
        .when(icon_only, |d| d.w(px(h)))
        .when(!icon_only, |d| d.px(px(px_pad)))
        .rounded(px(R_SM))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg));

    if let Some(icon) = leading_icon {
        el = el.child(Icon::new(icon).size(px(icon_size)).text_color(fg));
    }
    if !icon_only {
        el = el.child(
            div()
                .text_size(px(text_size))
                .font_weight(if variant == NvButtonVariant::Ghost {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::SEMIBOLD
                })
                .text_color(fg)
                .whitespace_nowrap()
                .child(label_str),
        );
    }
    if let Some(icon) = trailing_icon {
        el = el.child(Icon::new(icon).size(px(icon_size)).text_color(fg));
    }
    el
}
