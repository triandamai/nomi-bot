use gpui::{div, prelude::*, px, relative, AnyElement, Context, FontWeight};
use gpui_component::{Icon, IconName};

use crate::ds::blocks::{console_error_count, ConsoleLevel};
use crate::ds::primitives::{
    nv_badge, nv_button, NvBadgeTone, NvButtonSize, NvButtonVariant,
};
use crate::ds::shells::{nv_scroll_y_stretch, nv_top_bar};
use crate::ds::tokens::{NomiTokens, TEXT_META};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_console_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let err_count = console_error_count(&self.state.console_logs);
        let status_label = if err_count == 0 {
            "0 errors".to_owned()
        } else if err_count == 1 {
            "1 error".to_owned()
        } else {
            format!("{err_count} errors")
        };
        let status_tone = if err_count > 0 {
            NvBadgeTone::Danger
        } else {
            NvBadgeTone::Accent
        };

        let topbar = nv_top_bar(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    Icon::new(IconName::SquareTerminal)
                        .size(px(14.0))
                        .flex_shrink_0()
                        .text_color(t.text_2),
                )
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child("Console"),
                )
                .child(nv_badge(status_label, status_tone, err_count > 0, &t))
                .into_any_element(),
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    nv_button(
                        "console-clear",
                        "Clear",
                        NvButtonVariant::Ghost,
                        NvButtonSize::Sm,
                        None,
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.clear_console();
                        cx.notify();
                    })),
                )
                .child(
                    nv_button(
                        "console-close",
                        "",
                        NvButtonVariant::Ghost,
                        NvButtonSize::Sm,
                        Some(IconName::Close),
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.console_open = false;
                        cx.notify();
                    })),
                )
                .into_any_element(),
            true,
            &t,
        );

        let mut list = div().w_full().flex_shrink_0().flex().flex_col();
        if self.state.console_logs.is_empty() {
            list = list.child(
                div()
                    .w_full()
                    .px(px(16.0))
                    .py(px(28.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        Icon::new(IconName::SquareTerminal)
                            .size(px(18.0))
                            .text_color(t.text_3),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_META))
                            .text_color(t.text_3)
                            .child("No console output yet."),
                    ),
            );
        } else {
            for line in &self.state.console_logs {
                let (dot_color, fg) = match line.level {
                    ConsoleLevel::Ok => (t.accent, t.accent_text),
                    ConsoleLevel::Info => (t.text_3, t.text_2),
                    ConsoleLevel::Err => (t.danger, t.danger),
                };
                list = list.child(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .px(px(12.0))
                        .py(px(8.0))
                        .border_b_1()
                        .border_color(t.border)
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .child(
                            div()
                                .mt(px(5.0))
                                .w(px(6.0))
                                .h(px(6.0))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(dot_color),
                        )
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
                                .line_height(relative(1.45))
                                .text_color(fg)
                                .child(line.text.clone()),
                        ),
                );
            }
        }

        let count = self.state.console_logs.len();
        let line_label = if count == 1 {
            "1 line".to_owned()
        } else {
            format!("{count} lines")
        };

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .flex()
            .flex_col()
            .child(topbar)
            .child(nv_scroll_y_stretch(
                "console-panel-scroll",
                &self.console_scroll,
                list,
            ))
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .px(px(12.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(t.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(t.accent),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_3)
                                    .truncate()
                                    .child(self.state.gateway_addr.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .text_color(t.text_3)
                            .child(line_label),
                    ),
            )
            .into_any_element()
    }
}
