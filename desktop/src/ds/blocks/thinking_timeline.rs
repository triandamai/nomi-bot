use gpui::{div, prelude::*, px, relative, Div, FontWeight, SharedString, Stateful};
use gpui_component::{Icon, IconName};

use crate::ds::tokens::{NomiTokens, R_PILL, R_XS, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThinkingStepKind {
    Read,
    Edit,
    Run,
    Search,
    Think,
    #[allow(dead_code)]
    Check,
}

pub struct ThinkingStepView {
    pub kind: ThinkingStepKind,
    pub tool: String,
    pub target: Option<String>,
    pub detail: Option<String>,
    pub duration: Option<String>,
    pub added: Option<u32>,
    pub removed: Option<u32>,
    pub chips: Vec<String>,
    pub is_done: bool,
    pub is_error: bool,
}

fn step_icon(kind: ThinkingStepKind) -> Option<IconName> {
    match kind {
        ThinkingStepKind::Read => Some(IconName::File),
        ThinkingStepKind::Edit => Some(IconName::Folder),
        ThinkingStepKind::Run => Some(IconName::SquareTerminal),
        ThinkingStepKind::Search => Some(IconName::Globe),
        ThinkingStepKind::Think => Some(IconName::Info),
        ThinkingStepKind::Check => None,
    }
}

pub fn nv_thinking_timeline(
    id: impl Into<SharedString>,
    summary: impl Into<SharedString>,
    steps: &[ThinkingStepView],
    open: bool,
    working: bool,
    t: &NomiTokens,
) -> (Stateful<Div>, Option<Div>) {
    let trigger = div()
        .id(id.into())
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(6.0))
        .py(px(2.0))
        .cursor_pointer()
        .child(
            div()
                .text_size(px(TEXT_META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if working { t.accent_text } else { t.text_2 })
                .child(summary.into()),
        )
        .when(!steps.is_empty(), |d| {
            d.child(
                div()
                    .text_size(px(TEXT_META))
                    .text_color(t.text_3)
                    .child(format!(
                        "· {} {}",
                        steps.len(),
                        if steps.len() == 1 { "step" } else { "steps" }
                    )),
            )
        })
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
        let mut list = div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .pl(px(2.0))
            .pt(px(4.0));

        for step in steps {
            let node = if let Some(icon) = step_icon(step.kind) {
                div()
                    .w(px(16.0))
                    .h(px(16.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(icon).size(px(12.5)).text_color(if step.is_error {
                        t.danger
                    } else if step.is_done {
                        t.text_2
                    } else {
                        t.accent_text
                    }))
            } else {
                div()
                    .w(px(16.0))
                    .h(px(16.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded(px(R_PILL))
                            .bg(if step.is_error {
                                t.danger
                            } else if step.is_done {
                                t.accent
                            } else {
                                t.text_3
                            }),
                    )
            };

            let mut main_row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if step.is_error { t.danger } else { t.text })
                        .child(step.tool.clone()),
                );

            if let Some(tgt) = &step.target {
                main_row = main_row.child(
                    div()
                        .text_size(px(TEXT_META))
                        .text_color(t.text_3)
                        .truncate()
                        .child(tgt.clone()),
                );
            }
            if let Some(add) = step.added {
                main_row = main_row.child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.accent_text)
                        .child(format!("+{add}")),
                );
            }
            if let Some(rem) = step.removed {
                main_row = main_row.child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.danger)
                        .child(format!("-{rem}")),
                );
            }
            if let Some(dur) = &step.duration {
                main_row = main_row.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(t.text_3)
                        .child(dur.clone()),
                );
            }

            let mut content = div()
                .flex_1()
                .min_w_0()
                .pb(px(10.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(main_row);

            if let Some(det) = &step.detail {
                content = content.child(
                    div()
                        .text_size(px(TEXT_META))
                        .line_height(relative(1.45))
                        .text_color(t.text_3)
                        .child(det.clone()),
                );
            }

            if !step.chips.is_empty() {
                let mut chip_row = div().flex().flex_wrap().gap(px(5.0)).pt(px(2.0));
                for c in &step.chips {
                    chip_row = chip_row.child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(R_XS))
                            .bg(t.surface_2)
                            .border_1()
                            .border_color(t.border)
                            .text_size(px(11.0))
                            .text_color(t.text_2)
                            .child(c.clone()),
                    );
                }
                content = content.child(chip_row);
            }

            list = list.child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .flex()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(16.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(node)
                            .child(div().flex_1().w(px(1.0)).min_h(px(8.0)).bg(t.border)),
                    )
                    .child(content),
            );
        }

        if !working {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(16.0))
                            .h(px(16.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(R_PILL))
                            .bg(t.accent_soft)
                            .child(
                                Icon::new(IconName::Check)
                                    .size(px(11.0))
                                    .text_color(t.accent_text),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_META))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.accent_text)
                            .child("Finished"),
                    ),
            );
        }
        Some(list)
    } else {
        None
    };

    (trigger, panel)
}
