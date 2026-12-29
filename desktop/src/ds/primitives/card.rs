use gpui::{div, prelude::*, px, Div};

use crate::ds::tokens::{NomiTokens, R_LG};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvCardElevation {
    Flat,
    #[allow(dead_code)]
    Panel,
    Floating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NvCardPadding {
    None,
    Sm,
    Md,
}

pub fn nv_card(
    elevation: NvCardElevation,
    padding: NvCardPadding,
    t: &NomiTokens,
) -> Div {
    let (bg, border) = match elevation {
        NvCardElevation::Flat => (t.surface, t.border),
        NvCardElevation::Panel => (t.surface, t.border),
        NvCardElevation::Floating => (t.elevated, t.border_strong),
    };
    let pad = match padding {
        NvCardPadding::None => 0.0,
        NvCardPadding::Sm => 12.0,
        NvCardPadding::Md => 16.0,
    };

    let mut d = div()
        .flex_shrink_0()
        .rounded(px(R_LG))
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(t.text);

    if pad > 0.0 {
        d = d.p(px(pad));
    }
    if matches!(elevation, NvCardElevation::Floating) {
        d = d.shadow_lg();
    } else if matches!(elevation, NvCardElevation::Panel) {
        d = d.shadow_sm();
    }
    d
}
