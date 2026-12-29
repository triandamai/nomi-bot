use gpui::{div, prelude::*, px, relative, Div, FontWeight, SharedString, Stateful};
use gpui_component::{Icon, IconName};

use crate::ds::tokens::{NomiTokens, R_PILL};

pub fn nv_plan_card(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    manage_label: impl Into<SharedString>,
    percent: f32,
    usage_text: impl Into<SharedString>,
    meta_right: impl Into<SharedString>,
    t: &NomiTokens,
) -> Stateful<Div> {
    let pct = percent.clamp(0.0, 1.0);
    div()
        .id(id.into())
        .w_full()
        .px(px(13.0))
        .py(px(12.0))
        .rounded(px(12.0))
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .hover(|s| s.bg(t.surface_hover).border_color(t.border_strong))
        .cursor_pointer()
        .flex()
        .flex_col()
        .gap(px(9.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .truncate()
                        .child(title.into()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .flex_shrink_0()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_2)
                                .child(manage_label.into()),
                        )
                        .child(
                            Icon::new(IconName::ExternalLink)
                                .size(px(11.0))
                                .text_color(t.text_3),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(5.0))
                .rounded(px(R_PILL))
                .bg(t.surface_2)
                .overflow_hidden()
                .child(
                    div()
                        .w(relative(pct))
                        .h_full()
                        .rounded(px(R_PILL))
                        .bg(t.accent),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.accent_text)
                        .truncate()
                        .child(usage_text.into()),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_3)
                        .flex_shrink_0()
                        .child(meta_right.into()),
                ),
        )
}
