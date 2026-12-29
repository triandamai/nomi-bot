use gpui::{div, prelude::*, px, relative, AnyElement, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::tokens::{CrewId, NomiTokens, R_MD, R_SM, R_XL, TEXT_BODY, TEXT_CONTROL, TEXT_META};

pub fn nv_user_turn(
    text: impl Into<SharedString>,
    attachments: &[String],
    time: Option<SharedString>,
    t: &NomiTokens,
) -> Div {
    let mut bubble = div()
        .max_w(px(560.0))
        .px(px(15.0))
        .py(px(10.0))
        .rounded(px(R_XL - 2.0))
        .rounded_br(px(4.0))
        .bg(t.surface_2)
        .border_1()
        .border_color(t.border)
        .flex()
        .flex_col()
        .gap(px(8.0));

    if !attachments.is_empty() {
        let mut files_row = div().flex().flex_wrap().gap(px(6.0));
        for file in attachments {
            files_row = files_row.child(
                div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(R_SM))
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.border)
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(Icon::new(IconName::File).size(px(12.0)).text_color(t.text_3))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.text_2)
                            .child(file.clone()),
                    ),
            );
        }
        bubble = bubble.child(files_row);
    }

    bubble = bubble.child(
        div()
            .text_size(px(TEXT_BODY))
            .line_height(relative(1.5))
            .text_color(t.text)
            .child(text.into()),
    );

    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_end()
        .gap(px(4.0))
        .child(bubble)
        .when_some(time, |d, ts| {
            d.child(
                div()
                    .pr(px(4.0))
                    .text_size(px(11.0))
                    .text_color(t.text_3)
                    .child(ts),
            )
        })
}

#[allow(clippy::too_many_arguments)]
pub fn nv_crew_turn(
    crew: CrewId,
    speaker: impl Into<SharedString>,
    role: Option<&'static str>,
    elapsed: Option<SharedString>,
    body_elements: Vec<AnyElement>,
    actions: Option<AnyElement>,
    follow_ups: Option<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let mut col = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(9.0))
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(TEXT_CONTROL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(speaker.into()),
                )
                .when_some(role, |d, r| {
                    d.child(
                        div()
                            .px(px(6.0))
                            .py(px(1.5))
                            .rounded(px(5.0))
                            .bg(t.surface_2)
                            .text_size(px(10.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.text_3)
                            .child(r),
                    )
                })
                .when_some(elapsed, |d, el| {
                    d.child(
                        div()
                            .text_size(px(TEXT_META))
                            .text_color(t.text_3)
                            .child(el),
                    )
                }),
        );

    for el in body_elements {
        col = col.child(div().w_full().flex_shrink_0().child(el));
    }

    if let Some(act) = actions {
        col = col.child(
            div()
                .w_full()
                .flex_shrink_0()
                .pt(px(2.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(act),
        );
    }

    if let Some(fu) = follow_ups {
        col = col.child(
            div()
                .w_full()
                .flex_shrink_0()
                .pt(px(4.0))
                .flex()
                .flex_wrap()
                .gap(px(6.0))
                .child(fu),
        );
    }

    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(12.0))
        .child(
            div()
                .pt(px(2.0))
                .flex_shrink_0()
                .rounded(px(R_MD))
                .child(nv_mascot(crew, 22.0)),
        )
        .child(col)
}
