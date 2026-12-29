use gpui::{div, prelude::*, px, relative, AnyElement, Div, FontWeight, SharedString, Stateful};
use gpui_component::{Icon, IconName};

use crate::ds::primitives::badge::{nv_badge, NvBadgeTone};
use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{NomiTokens, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffFileStatus {
    Created,
    Edited,
    #[allow(dead_code)]
    Deleted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Add,
    Del,
}

#[derive(Debug, Clone)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct DiffFileView {
    pub path: String,
    pub status: DiffFileStatus,
    pub lines: Vec<DiffLine>,
}

pub fn diff_line_stats(lines: &[DiffLine]) -> (u32, u32) {
    let mut added = 0u32;
    let mut removed = 0u32;
    for l in lines {
        match l.kind {
            DiffLineKind::Add => added += 1,
            DiffLineKind::Del => removed += 1,
            DiffLineKind::Context => {}
        }
    }
    (added, removed)
}

pub fn nv_file_diff_card(
    toggle_id: impl Into<SharedString>,
    file: &DiffFileView,
    collapsed: bool,
    t: &NomiTokens,
) -> (Stateful<Div>, Option<Div>) {
    let (added, removed) = diff_line_stats(&file.lines);
    let (status_label, status_tone, icon) = match file.status {
        DiffFileStatus::Created => ("Created", NvBadgeTone::Accent, IconName::Plus),
        DiffFileStatus::Edited => ("Edited", NvBadgeTone::Neutral, IconName::File),
        DiffFileStatus::Deleted => ("Deleted", NvBadgeTone::Danger, IconName::Delete),
    };

    let header = div()
        .id(toggle_id.into())
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .py(px(9.0))
        .bg(t.rail)
        .when(!collapsed, |d| d.border_b_1().border_color(t.border))
        .cursor_pointer()
        .hover(|s| s.bg(t.surface_hover))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.0))
                .min_w_0()
                .child(
                    Icon::new(if collapsed {
                        IconName::ChevronRight
                    } else {
                        IconName::ChevronDown
                    })
                    .size(px(13.0))
                    .flex_shrink_0()
                    .text_color(t.text_3),
                )
                .child(Icon::new(icon).size(px(13.0)).flex_shrink_0().text_color(t.text_2))
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text)
                        .truncate()
                        .child(file.path.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_shrink_0()
                .when(added > 0, |d| {
                    d.child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.accent_text)
                            .child(format!("+{added}")),
                    )
                })
                .when(removed > 0, |d| {
                    d.child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.danger)
                            .child(format!("-{removed}")),
                    )
                })
                .child(nv_badge(status_label, status_tone, false, t)),
        );

    let body = if collapsed {
        None
    } else {
        let mut rows = div()
            .w_full()
            .flex_shrink_0()
            .bg(t.bg)
            .py(px(6.0))
            .flex()
            .flex_col();
        for line in &file.lines {
            let (row_bg, gutter_fg, marker, text_fg) = match line.kind {
                DiffLineKind::Add => (t.accent_soft, t.accent_text, "+", t.text),
                DiffLineKind::Del => (t.danger_soft, t.danger, "-", t.text_2),
                DiffLineKind::Context => (gpui::rgba(0x00000000).into(), t.text_3, " ", t.text_2),
            };
            let old_s = line.old_line.map(|n| n.to_string()).unwrap_or_default();
            let new_s = line.new_line.map(|n| n.to_string()).unwrap_or_default();
            rows = rows.child(
                div()
                    .w_full()
                    .px(px(10.0))
                    .py(px(2.0))
                    .bg(row_bg)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(24.0))
                            .flex_shrink_0()
                            .text_size(px(10.5))
                            .text_color(t.text_3)
                            .child(old_s),
                    )
                    .child(
                        div()
                            .w(px(24.0))
                            .flex_shrink_0()
                            .text_size(px(10.5))
                            .text_color(t.text_3)
                            .child(new_s),
                    )
                    .child(
                        div()
                            .w(px(12.0))
                            .flex_shrink_0()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(gutter_fg)
                            .child(marker),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.5))
                            .line_height(relative(1.45))
                            .text_color(text_fg)
                            .child(line.text.clone()),
                    ),
            );
        }
        Some(rows)
    };

    (header, body)
}

pub fn nv_code_snippet_card(
    title: impl Into<SharedString>,
    language: Option<&'static str>,
    code: impl Into<SharedString>,
    copy_btn: AnyElement,
    t: &NomiTokens,
) -> Div {
    nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(12.0))
                .py(px(8.0))
                .bg(t.rail)
                .border_b_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .min_w_0()
                        .child(Icon::new(IconName::File).size(px(13.0)).text_color(t.text_3))
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text)
                                .truncate()
                                .child(title.into()),
                        )
                        .when_some(language, |d, lang| {
                            d.child(nv_badge(lang, NvBadgeTone::Neutral, false, t))
                        }),
                )
                .child(copy_btn),
        )
        .child(
            div()
                .p(px(12.0))
                .bg(t.bg)
                .text_size(px(12.0))
                .line_height(relative(1.55))
                .text_color(t.text_2)
                .child(code.into()),
        )
}

pub fn nv_shell_output_card(
    toggle_id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    output: Option<String>,
    is_error: bool,
    log_open: bool,
    t: &NomiTokens,
) -> Div {
    let has_out = output.as_ref().is_some_and(|s| !s.trim().is_empty());

    let mut card = nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .id(toggle_id.into())
                .px(px(12.0))
                .py(px(8.0))
                .bg(t.rail)
                .when(log_open && has_out, |d| d.border_b_1().border_color(t.border))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .min_w_0()
                        .child(
                            Icon::new(IconName::SquareTerminal)
                                .size(px(13.0))
                                .text_color(t.text_3),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_2)
                                .truncate()
                                .child(title.into()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_shrink_0()
                        .when(has_out, |d| {
                            d.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_3)
                                    .child(if log_open { "Hide log" } else { "Show log" }),
                            )
                        })
                        .child(if is_error {
                            nv_badge("Needs attention", NvBadgeTone::Danger, true, t)
                        } else {
                            nv_badge("Done", NvBadgeTone::Accent, true, t)
                        }),
                ),
        );

    if log_open {
        if let Some(out) = output.filter(|s| !s.trim().is_empty()) {
            card = card.child(
                div()
                    .p(px(12.0))
                    .bg(t.bg)
                    .text_size(px(11.5))
                    .line_height(relative(1.5))
                    .text_color(t.text_2)
                    .child(out),
            );
        }
    }
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_line_stats_counts_add_and_delete() {
        let lines = vec![
            DiffLine { kind: DiffLineKind::Context, old_line: Some(1), new_line: Some(1), text: "a".into() },
            DiffLine { kind: DiffLineKind::Del, old_line: Some(2), new_line: None, text: "b".into() },
            DiffLine { kind: DiffLineKind::Add, old_line: None, new_line: Some(2), text: "c".into() },
            DiffLine { kind: DiffLineKind::Add, old_line: None, new_line: Some(3), text: "d".into() },
        ];
        assert_eq!(diff_line_stats(&lines), (2, 1));
    }
}
