use gpui::{div, prelude::*, px, AnyElement, Div, FontWeight, SharedString, Stateful};
use gpui_component::{Icon, IconName};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::tokens::{CrewId, NomiTokens, R_XS, TEXT_CONTROL, TEXT_META};

#[allow(clippy::too_many_arguments)]
pub fn nv_inbox_row(
    check_id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    time: impl Into<SharedString>,
    crew: CrewId,
    done: bool,
    trailing_action: Option<AnyElement>,
    t: &NomiTokens,
) -> (Div, Stateful<Div>) {
    let check_btn = div()
        .id(check_id.into())
        .w(px(22.0))
        .h(px(22.0))
        .flex_shrink_0()
        .rounded(px(R_XS))
        .border_1()
        .border_color(if done { t.accent } else { t.border_strong })
        .bg(if done { t.accent } else { t.bg })
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .when(done, |d| {
            d.child(Icon::new(IconName::Check).size(px(12.0)).text_color(t.accent_ink))
        });

    let row = div()
        .w_full()
        .px(px(16.0))
        .py(px(12.0))
        .border_b_1()
        .border_color(t.border)
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(nv_mascot(crew, 20.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(TEXT_CONTROL))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if done { t.text_3 } else { t.text })
                        .truncate()
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .text_color(t.text_3)
                        .truncate()
                        .child(detail.into()),
                ),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(t.text_3)
                .flex_shrink_0()
                .child(time.into()),
        )
        .when_some(trailing_action, |d, a| d.child(a));

    (row, check_btn)
}
