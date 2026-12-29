use gpui::{div, prelude::*, px, relative, AnyElement, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::blocks::mascot::nv_mascot;
use crate::ds::primitives::badge::{nv_badge, NvBadgeTone};
use crate::ds::primitives::card::{nv_card, NvCardElevation, NvCardPadding};
use crate::ds::tokens::{CrewId, NomiTokens, R_PILL, TEXT_CONTROL, TEXT_META, TEXT_TITLE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoItemState {
    Done,
    Running,
    Waiting,
}

pub struct TodoItemView {
    pub text: String,
    pub state: TodoItemState,
}

pub fn nv_todo_card(
    crew: CrewId,
    title: impl Into<SharedString>,
    items: &[TodoItemView],
    t: &NomiTokens,
) -> Div {
    let done_count = items.iter().filter(|i| i.state == TodoItemState::Done).count();
    let mut list = div().flex().flex_col();
    for (idx, item) in items.iter().enumerate() {
        let is_last = idx + 1 == items.len();
        let (icon, fg) = match item.state {
            TodoItemState::Done => (IconName::CircleCheck, t.accent_text),
            TodoItemState::Running => (IconName::LoaderCircle, t.info),
            TodoItemState::Waiting => (IconName::Minus, t.text_3),
        };
        list = list.child(
            div()
                .px(px(16.0))
                .py(px(10.0))
                .when(!is_last, |d| d.border_b_1().border_color(t.border))
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(Icon::new(icon).size(px(14.0)).flex_shrink_0().text_color(fg))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(TEXT_CONTROL))
                        .text_color(if item.state == TodoItemState::Done {
                            t.text_3
                        } else {
                            t.text
                        })
                        .child(item.text.clone()),
                ),
        );
    }

    nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(16.0))
                .py(px(12.0))
                .border_b_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(9.0))
                        .child(nv_mascot(crew, 20.0))
                        .child(
                            div()
                                .text_size(px(TEXT_TITLE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text)
                                .child(title.into()),
                        ),
                )
                .child(nv_badge(
                    format!("{done_count}/{}", items.len()),
                    NvBadgeTone::Neutral,
                    false,
                    t,
                )),
        )
        .child(list)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanRunState {
    Proposed,
    Active,
    Done,
    Stopped,
}

pub struct PlanStepView {
    pub label: String,
    pub state: TodoItemState,
    pub owner: Option<CrewId>,
    pub added: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn nv_plan_run_card(
    title: impl Into<SharedString>,
    version: u32,
    state: PlanRunState,
    steps: &[PlanStepView],
    footer: Option<AnyElement>,
    t: &NomiTokens,
) -> Div {
    let (badge_text, tone) = match state {
        PlanRunState::Proposed => ("Ready to review", NvBadgeTone::Neutral),
        PlanRunState::Active => ("In progress", NvBadgeTone::Warn),
        PlanRunState::Done => ("Done", NvBadgeTone::Accent),
        PlanRunState::Stopped => ("Paused", NvBadgeTone::Danger),
    };

    let mut list = div().flex().flex_col();
    for (idx, step) in steps.iter().enumerate() {
        let is_last = idx + 1 == steps.len();
        let (icon, fg) = match step.state {
            TodoItemState::Done => (IconName::CircleCheck, t.accent_text),
            TodoItemState::Running => (IconName::LoaderCircle, t.warn),
            TodoItemState::Waiting => (IconName::Minus, t.text_3),
        };
        list = list.child(
            div()
                .px(px(16.0))
                .py(px(10.0))
                .when(step.added, |d| d.bg(t.accent_soft))
                .when(!is_last, |d| d.border_b_1().border_color(t.border))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(9.0))
                        .min_w_0()
                        .child(Icon::new(icon).size(px(13.5)).flex_shrink_0().text_color(fg))
                        .child(
                            div()
                                .text_size(px(TEXT_CONTROL))
                                .text_color(t.text)
                                .truncate()
                                .child(step.label.clone()),
                        ),
                )
                .when_some(step.owner, |d, owner| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .flex_shrink_0()
                            .child(nv_mascot(owner, 16.0))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(t.text_3)
                                    .child(owner.display_name()),
                            ),
                    )
                }),
        );
    }

    let mut card = nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(16.0))
                .py(px(13.0))
                .border_b_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(TEXT_TITLE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text)
                                .truncate()
                                .child(title.into()),
                        )
                        .child(nv_badge(format!("v{version}"), NvBadgeTone::Neutral, false, t)),
                )
                .child(nv_badge(badge_text, tone, state == PlanRunState::Active, t)),
        )
        .child(list);

    if let Some(f) = footer {
        card = card.child(
            div()
                .px(px(16.0))
                .py(px(11.0))
                .bg(t.rail)
                .border_t_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .child(f),
        );
    }
    card
}

pub fn nv_task_progress_card(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    progress: f32,
    eta: impl Into<SharedString>,
    t: &NomiTokens,
) -> Div {
    let pct = progress.clamp(0.0, 1.0);
    nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
        .w_full()
        .flex()
        .flex_col()
        .gap(px(9.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(TEXT_CONTROL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(title.into()),
                )
                .child(nv_badge(
                    format!("{}%", (pct * 100.0).round() as u32),
                    NvBadgeTone::Accent,
                    false,
                    t,
                )),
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
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .text_color(t.text_2)
                        .child(detail.into()),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_3)
                        .child(eta.into()),
                ),
        )
}
