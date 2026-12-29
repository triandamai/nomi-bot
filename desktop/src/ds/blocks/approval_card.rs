use gpui::{div, prelude::*, px, relative, AnyElement, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::primitives::badge::{nv_badge, NvBadgeTone};
use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{CrewId, NomiTokens, TEXT_META, TEXT_TITLE};

#[allow(clippy::too_many_arguments)]
pub fn nv_approval_card(
    crew: CrewId,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    status_label: impl Into<SharedString>,
    status_tone: NvBadgeTone,
    fields: &[(String, String)],
    remembered: bool,
    footer: Option<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let mut card = nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(16.0))
                .py(px(14.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .min_w_0()
                        .child(nv_mascot(crew, 32.0))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(TEXT_TITLE))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .truncate()
                                        .child(title.into()),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_META))
                                        .text_color(t.text_3)
                                        .truncate()
                                        .child(subtitle.into()),
                                ),
                        ),
                )
                .child(nv_badge(status_label, status_tone, true, t)),
        );

    if !fields.is_empty() {
        let mut dl = div()
            .px(px(16.0))
            .pb(px(14.0))
            .flex()
            .flex_col()
            .gap(px(6.0));
        for (k, v) in fields {
            dl = dl.child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(TEXT_META))
                            .text_color(t.text_3)
                            .flex_shrink_0()
                            .child(k.clone()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(TEXT_META))
                            .line_height(relative(1.4))
                            .text_color(t.text_2)
                            .child(v.clone()),
                    ),
            );
        }
        card = card.child(dl);
    }

    if footer.is_some() || remembered {
        card = card.child(
            div()
                .px(px(16.0))
                .py(px(11.0))
                .bg(t.rail)
                .border_t_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div().when(remembered, |d| {
                        d.flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                Icon::new(IconName::CircleCheck)
                                    .size(px(12.0))
                                    .text_color(t.accent_text),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_3)
                                    .child("Saved for next time"),
                            )
                    }),
                )
                .child(div().flex().items_center().gap(px(8.0)).when_some(footer, |d, f| d.child(f))),
        );
    }
    card
}
