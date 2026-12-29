use gpui::{div, prelude::*, px, AnyElement, Div, FontWeight, SharedString, Stateful};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{Icon, IconName};

use crate::ds::tokens::{NomiTokens, R_MD, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleLevel {
    Ok,
    Info,
    Err,
}

#[derive(Debug, Clone)]
pub struct ConsoleLineView {
    pub time: String,
    pub level: ConsoleLevel,
    pub text: String,
}

pub fn console_error_count(lines: &[ConsoleLineView]) -> usize {
    lines.iter().filter(|l| l.level == ConsoleLevel::Err).count()
}

pub fn nv_build_console(
    toggle_id: impl Into<SharedString>,
    lines: &[ConsoleLineView],
    open: bool,
    t: &NomiTokens,
) -> (Stateful<Div>, Option<AnyElement>) {
    let err_count = console_error_count(lines);
    let status_text = if err_count == 0 {
        "0 errors".to_owned()
    } else if err_count == 1 {
        "1 error".to_owned()
    } else {
        format!("{err_count} errors")
    };

    let bar = div()
        .id(toggle_id.into())
        .w_full()
        .h(px(34.0))
        .px(px(12.0))
        .rounded(px(R_MD))
        .when(open, |d| d.rounded_b(px(0.0)).border_b_0())
        .bg(t.rail)
        .border_1()
        .border_color(t.border)
        .hover(|s| s.bg(t.surface_hover))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    Icon::new(IconName::SquareTerminal)
                        .size(px(13.0))
                        .text_color(t.text_2),
                )
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text_2)
                        .child("Console"),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if err_count > 0 {
                            t.danger
                        } else {
                            t.accent_text
                        })
                        .child(status_text),
                ),
        )
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronUp
            })
            .size(px(13.0))
            .text_color(t.text_3),
        );

    let body = if open {
        let mut inner = div()
            .w_full()
            .px(px(12.0))
            .py(px(8.0))
            .flex()
            .flex_col()
            .gap(px(4.0));
        for line in lines {
            let fg = match line.level {
                ConsoleLevel::Ok => t.accent_text,
                ConsoleLevel::Info => t.text_2,
                ConsoleLevel::Err => t.danger,
            };
            inner = inner.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .text_color(t.text_3)
                            .child(line.time.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.5))
                            .text_color(fg)
                            .child(line.text.clone()),
                    ),
            );
        }
        Some(
            div()
                .w_full()
                .max_h(px(148.0))
                .rounded_b(px(R_MD))
                .bg(t.bg)
                .border_1()
                .border_t_0()
                .border_color(t.border)
                .overflow_y_scrollbar()
                .child(inner)
                .into_any_element(),
        )
    } else {
        None
    };

    (bar, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_console_errors_accurately() {
        let lines = vec![
            ConsoleLineView { time: "10:00".into(), level: ConsoleLevel::Info, text: "boot".into() },
            ConsoleLineView { time: "10:01".into(), level: ConsoleLevel::Ok, text: "ok".into() },
            ConsoleLineView { time: "10:02".into(), level: ConsoleLevel::Err, text: "fail".into() },
        ];
        assert_eq!(console_error_count(&lines), 1);
    }
}
