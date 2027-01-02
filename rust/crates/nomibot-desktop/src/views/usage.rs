use gpui::{div, prelude::*, px, Context, Div, FontWeight};

use super::organization::{list_card, one_line, section};
use crate::ds::blocks::{nv_state_banner, NvStateKind};
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::shells::{nv_scroll_y, nv_top_bar};
use crate::ds::tokens::{NomiTokens, TEXT_CONTROL, TEXT_META, TEXT_TITLE};
use crate::usage::requests;
use crate::NomiBotApp;
use nomibot_core::{UsagePeriod, UsageReport};

const TALLEST_BAR: f32 = 130.0;

impl NomiBotApp {
    pub fn render_usage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let usage = &self.state.usage;
        let mut periods = nv_segmented_track(&t).w(px(220.0));
        for (id, label, period) in [
            ("usage-week", "This week", UsagePeriod::Week),
            ("usage-month", "This month", UsagePeriod::Month),
        ] {
            periods = periods.child(
                nv_segmented_option(id, label, None, usage.period == period, &t)
                    .debug_selector(|| id.into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.show_usage(period);
                        cx.notify();
                    })),
            );
        }
        let top_bar = nv_top_bar(
            div()
                .text_size(px(TEXT_TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child("Usage")
                .into_any_element(),
            periods.into_any_element(),
            true,
            &t,
        );

        let content = if let Some(error) = &usage.error {
            div().child(nv_state_banner(
                NvStateKind::Error,
                "Usage could not load",
                Some(error.clone().into()),
                None,
                &t,
            ))
        } else if usage.report.total == 0 {
            div().child(nv_state_banner(
                NvStateKind::Empty,
                match usage.period {
                    UsagePeriod::Week => "Nothing used this week",
                    UsagePeriod::Month => "Nothing used this month",
                },
                Some("Each time someone in your crew works, it is counted here.".into()),
                None,
                &t,
            ))
        } else {
            div()
                .flex()
                .items_start()
                .gap(px(20.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(20.0))
                        .child(chart(&usage.report, &t))
                        .child(self.usage_sources_card(&t)),
                )
                .child(self.usage_crew(&t))
        };

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(top_bar)
            .child(nv_scroll_y(
                "usage-scroll",
                &self.usage_scroll,
                content
                    .w_full()
                    .max_w(px(1080.0))
                    .mx_auto()
                    .px(px(28.0))
                    .py(px(24.0)),
            ))
    }

    fn usage_crew(&self, t: &NomiTokens) -> Div {
        let mut card = list_card(t);
        for (index, member) in self.state.usage.report.crew.iter().enumerate() {
            card = card.child(
                row(index, t)
                    .child(div().flex_shrink_0().child(self.crew_face(&member.agent_id, 26.0)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(one_line(member.name.clone(), TEXT_CONTROL).text_color(t.text)),
                    )
                    .child(number(member.count, t)),
            );
        }
        titled("By crew member", card, t).w(px(320.0)).flex_shrink_0()
    }

    fn usage_sources_card(&self, t: &NomiTokens) -> Div {
        let mut card = list_card(t);
        for (index, source) in self.state.usage_sources().into_iter().enumerate() {
            card = card.child(
                row(index, t)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(TEXT_CONTROL))
                                    .text_color(t.text)
                                    .child(source.name),
                            )
                            .child(
                                div()
                                    .text_size(px(TEXT_META))
                                    .text_color(t.text_2)
                                    .child(source.about),
                            ),
                    )
                    .child(number(source.count, t)),
            );
        }
        titled("What they ran on", card, t).child(
            div()
                .text_size(px(TEXT_META))
                .text_color(t.text_2)
                .child("Nomi cannot see how much is left on your plans. Check that with each one."),
        )
    }
}

fn titled(label: &'static str, card: Div, t: &NomiTokens) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(section(label, t))
        .child(card)
}

fn row(index: usize, t: &NomiTokens) -> Div {
    div()
        .w_full()
        .flex_shrink_0()
        .px(px(16.0))
        .py(px(10.0))
        .when(index > 0, |d| d.border_t_1().border_color(t.border))
        .flex()
        .items_center()
        .gap(px(12.0))
}

fn number(count: u32, t: &NomiTokens) -> Div {
    div()
        .flex_shrink_0()
        .text_size(px(TEXT_CONTROL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text)
        .child(count.to_string())
}

/// One bar for each part of the period, with its number on top.
fn chart(report: &UsageReport, t: &NomiTokens) -> Div {
    let most = report.bars.iter().map(|bar| bar.count).max().unwrap_or(0).max(1);
    let mut bars = div().w_full().flex().items_end().gap(px(10.0));
    for bar in &report.bars {
        let used = bar.count > 0;
        let height = (bar.count as f32 / most as f32 * TALLEST_BAR).max(2.0);
        bars = bars.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.0))
                .text_size(px(TEXT_META))
                .text_color(t.text_2)
                .child(
                    div()
                        .h(px(18.0))
                        .text_color(t.text)
                        .when(used, |d| d.child(bar.count.to_string())),
                )
                .child(
                    div()
                        .w_full()
                        .max_w(px(36.0))
                        .h(px(height))
                        .rounded_t(px(4.0))
                        .bg(if used { t.accent } else { t.border }),
                )
                .child(div().flex_shrink_0().child(bar.label.clone())),
        );
    }
    let card = nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .text_size(px(TEXT_TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child(requests(report.total)),
        )
        .child(bars);
    titled("Over time", card, t)
        .debug_selector(|| "usage-chart".into())
        .w_full()
}
