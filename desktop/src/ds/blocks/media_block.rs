use gpui::{div, prelude::*, px, relative, AnyElement, Div, FontWeight, SharedString, Stateful};
use gpui_component::{Icon, IconName};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::primitives::badge::{nv_badge, NvBadgeTone};
use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{CrewId, NomiTokens, R_LG, R_MD, R_PILL, R_SM, TEXT_CONTROL, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CitationKind {
    Web,
    File,
}

#[derive(Debug, Clone)]
pub struct CitationItem {
    pub index: usize,
    pub title: String,
    pub detail: String,
    pub kind: CitationKind,
    pub pages: Vec<u32>,
}

pub fn nv_citations_block(
    toggle_id: impl Into<SharedString>,
    sources: &[CitationItem],
    open: bool,
    t: &NomiTokens,
) -> (Stateful<Div>, Option<Div>) {
    let mut chips = div().flex().flex_wrap().items_center().gap(px(6.0));
    for s in sources {
        chips = chips.child(
            div()
                .px(px(7.0))
                .py(px(2.0))
                .rounded(px(R_PILL))
                .bg(t.surface_2)
                .border_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(t.accent_text)
                        .child(s.index.to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_2)
                        .truncate()
                        .child(s.title.clone()),
                ),
        );
    }

    let trigger = div()
        .id(toggle_id.into())
        .w_full()
        .flex_shrink_0()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .cursor_pointer()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text_3)
                        .child(format!("{} sources", sources.len())),
                )
                .child(chips),
        )
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(px(13.0))
            .text_color(t.text_3),
        );

    let panel = if open {
        let mut card = nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
            .w_full()
            .flex_shrink_0()
            .overflow_hidden()
            .flex()
            .flex_col();
        for (i, s) in sources.iter().enumerate() {
            let is_last = i + 1 == sources.len();
            let icon = match s.kind {
                CitationKind::Web => IconName::Globe,
                CitationKind::File => IconName::File,
            };
            let page_label = if s.pages.is_empty() {
                None
            } else {
                let joined = s
                    .pages
                    .iter()
                    .map(|p| p.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(format!("p. {joined}"))
            };
            card = card.child(
                div()
                    .px(px(14.0))
                    .py(px(10.0))
                    .when(!is_last, |d| d.border_b_1().border_color(t.border))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .min_w_0()
                            .child(
                                div()
                                    .w(px(20.0))
                                    .h(px(20.0))
                                    .flex_shrink_0()
                                    .rounded(px(R_SM))
                                    .bg(t.surface_2)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.accent_text)
                                            .child(s.index.to_string()),
                                    ),
                            )
                            .child(Icon::new(icon).size(px(13.0)).flex_shrink_0().text_color(t.text_3))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(TEXT_CONTROL))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(t.text)
                                            .truncate()
                                            .child(s.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_3)
                                            .truncate()
                                            .child(s.detail.clone()),
                                    ),
                            ),
                    )
                    .when_some(page_label, |d, pl| {
                        d.child(nv_badge(pl, NvBadgeTone::Neutral, false, t))
                    }),
            );
        }
        Some(card)
    } else {
        None
    };

    (trigger, panel)
}

#[allow(clippy::too_many_arguments)]
pub fn nv_voice_block(
    label: impl Into<SharedString>,
    duration_label: impl Into<SharedString>,
    transcript: impl Into<SharedString>,
    playing: bool,
    transcript_open: bool,
    play_btn: AnyElement,
    transcript_toggle: AnyElement,
    t: &NomiTokens,
) -> Div {
    let heights = [
        8.0, 14.0, 22.0, 16.0, 12.0, 26.0, 18.0, 10.0, 24.0, 20.0, 14.0, 28.0, 18.0, 12.0, 22.0,
        16.0, 10.0, 20.0, 24.0, 14.0, 10.0, 18.0, 12.0, 8.0,
    ];
    let active_bars = if playing { 13 } else { 8 };
    let mut wave = div().flex().items_center().gap(px(3.0)).h(px(30.0));
    for (idx, h) in heights.iter().enumerate() {
        wave = wave.child(
            div()
                .w(px(3.0))
                .h(px(*h))
                .rounded(px(R_PILL))
                .bg(if idx < active_bars {
                    t.accent
                } else {
                    t.surface_2
                }),
        );
    }

    let mut card = nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(14.0))
                .py(px(12.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(play_btn)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(TEXT_CONTROL))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(t.text)
                                        .child(label.into()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text_3)
                                        .child(duration_label.into()),
                                ),
                        )
                        .child(wave),
                )
                .child(transcript_toggle),
        );

    if transcript_open {
        card = card.child(
            div()
                .px(px(14.0))
                .py(px(11.0))
                .bg(t.rail)
                .border_t_1()
                .border_color(t.border)
                .text_size(px(TEXT_META))
                .line_height(relative(1.5))
                .text_color(t.text_2)
                .child(transcript.into()),
        );
    }
    card
}

pub fn nv_memory_chip(
    toggle_id: impl Into<SharedString>,
    summary: impl Into<SharedString>,
    facts: &[String],
    open: bool,
    undone: bool,
    undo_btn: Option<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let mut wrap = div().w_full().flex_shrink_0().flex().flex_col().gap(px(6.0));
    let pill = div()
        .id(toggle_id.into())
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(R_PILL))
        .bg(if undone { t.surface_2 } else { t.accent_soft })
        .border_1()
        .border_color(t.border)
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            Icon::new(IconName::BookOpen)
                .size(px(12.5))
                .text_color(if undone { t.text_3 } else { t.accent_text }),
        )
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if undone { t.text_3 } else { t.accent_text })
                .child(summary.into()),
        )
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(px(12.0))
            .text_color(t.text_3),
        );

    wrap = wrap.child(div().flex().items_center().gap(px(8.0)).child(pill));

    if open && !facts.is_empty() {
        let mut inner = nv_card(NvCardElevation::Flat, NvCardPadding::Sm, t)
            .flex()
            .flex_col()
            .gap(px(6.0));
        for f in facts {
            inner = inner.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(t.accent))
                    .child(
                        div()
                            .text_size(px(TEXT_META))
                            .text_color(if undone { t.text_3 } else { t.text_2 })
                            .child(f.clone()),
                    ),
            );
        }
        if let Some(u) = undo_btn {
            inner = inner.child(div().pt(px(4.0)).flex().justify_end().child(u));
        }
        wrap = wrap.child(inner);
    }
    wrap
}

pub fn nv_image_preview_card(
    title: impl Into<SharedString>,
    caption: impl Into<SharedString>,
    crew: CrewId,
    t: &NomiTokens,
) -> Div {
    nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .max_w(px(380.0))
        .flex_shrink_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .h(px(160.0))
                .flex_shrink_0()
                .bg(t.rail)
                .border_b_1()
                .border_color(t.border)
                .p(px(12.0))
                .child(
                    div()
                        .size_full()
                        .rounded(px(R_MD))
                        .bg(t.bg)
                        .border_1()
                        .border_color(t.border_strong)
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .child(nv_mascot(crew, 44.0))
                        .child(
                            div()
                                .px(px(9.0))
                                .py(px(3.0))
                                .rounded(px(R_LG))
                                .bg(t.surface)
                                .border_1()
                                .border_color(t.border)
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_2)
                                .child("16:9 Generated preview"),
                        ),
                ),
        )
        .child(
            div()
                .px(px(12.0))
                .py(px(10.0))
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
                        .text_color(t.text_3)
                        .child(caption.into()),
                ),
        )
}

#[allow(dead_code)]
fn _unused_r_md() -> f32 {
    R_MD
}
