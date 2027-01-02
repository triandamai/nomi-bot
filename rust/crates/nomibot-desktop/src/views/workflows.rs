use gpui::{
    div, prelude::*, px, relative, AnyElement, Context, Div, FontWeight, SharedString, Stateful,
    Window,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::switch::Switch;
use gpui_component::{Icon, IconName};

use super::new_crew::field;
use super::organization::{actions, button, list_card, one_line, section};
use crate::ds::blocks::{nv_agent_shape, nv_mascot, nv_setting_row, nv_state_banner, NvStateKind};
use crate::ds::primitives::{
    nv_button, nv_card, nv_choice_chip, NvButtonSize, NvButtonVariant, NvCardElevation,
    NvCardPadding,
};
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::shapes::resolve_agent_look;
use crate::ds::shells::{nv_scroll_y, nv_top_bar};
use crate::ds::tokens::{CrewId, NomiTokens, R_MD, TEXT_CONTROL, TEXT_META, TEXT_TITLE};
use crate::workflows::{RunProgress, StepRow, WorkflowDetails, WorkflowDraft, WorkflowRow, WEEKDAYS};
use crate::NomiBotApp;
use nomibot_core::WorkflowEvery;

impl NomiBotApp {
    fn step_input(
        &self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Entity<InputState> {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("What happens in this step?")
                .default_value(text.to_owned())
        });
        cx.subscribe_in(&input, window, |this, _, event, _, cx| {
            if let InputEvent::PressEnter { secondary: false } = event {
                this.save_workflow(cx);
            }
        })
        .detach();
        input
    }

    /// Fills the fields with the workflow that is about to be written.
    fn show_workflow_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &self.state.flows.draft else {
            return;
        };
        let name = draft.name.clone();
        self.set_time_text(window, cx);
        let texts: Vec<_> = draft.steps.iter().map(|s| s.text.clone()).collect();
        self.workflow_step_inputs = texts
            .iter()
            .map(|text| self.step_input(text, window, cx))
            .collect();
        self.workflow_name_input.update(cx, |input, cx| {
            input.set_value(name, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn set_time_text(&self, window: &mut Window, cx: &mut Context<Self>) {
        let time = self.state.flows.draft.as_ref().map(|d| d.time.clone());
        self.workflow_time_input
            .update(cx, |input, cx| input.set_value(time.unwrap_or_default(), window, cx));
    }

    /// Chooses when the workflow starts, and keeps the time that was typed.
    fn start_workflow_every(
        &mut self,
        every: Option<WorkflowEvery>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keep_time_text(cx);
        self.state.set_workflow_schedule(every);
        self.set_time_text(window, cx);
        cx.notify();
    }

    fn keep_time_text(&mut self, cx: &Context<Self>) {
        let time = self.workflow_time_input.read(cx).value().to_string();
        if let Some(draft) = &mut self.state.flows.draft {
            draft.time = time;
        }
    }

    fn add_workflow_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.add_workflow_step();
        let input = self.step_input("", window, cx);
        input.update(cx, |input, cx| input.focus(window, cx));
        self.workflow_step_inputs.push(input);
        cx.notify();
    }

    pub fn save_workflow(&mut self, cx: &mut Context<Self>) {
        self.keep_time_text(cx);
        let name = self.workflow_name_input.read(cx).value().to_string();
        let inputs = self.workflow_step_inputs.iter();
        let steps: Vec<_> = inputs.map(|i| i.read(cx).value().to_string()).collect();
        self.state.save_workflow(&name, &steps);
        cx.notify();
    }

    pub(super) fn crew_face(&self, agent_id: &str, size: f32) -> AnyElement {
        let mut crew = self.state.overview.iter().flat_map(|o| &o.agents);
        let seed = crew
            .find(|a| a.agent.id == agent_id)
            .map_or("", |a| a.agent.avatar_seed.as_str());
        let (shape, tone) = resolve_agent_look(agent_id, seed);
        nv_agent_shape(shape, tone, size, true).into_any_element()
    }

    pub fn render_workflows_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let draft = self.state.flows.draft.as_ref();
        let title = match draft {
            None => "Workflows",
            Some(draft) if draft.id.is_some() => "Edit workflow",
            Some(_) => "New workflow",
        };
        let rows = self.state.workflow_rows();
        let new = |id: &'static str| {
            button(id, "New workflow", NvButtonVariant::Primary, Some(IconName::Plus), &t)
                .debug_selector(|| "new-workflow".into())
                .on_click(cx.listener(|this, _, window, cx| {
                    this.state.new_workflow();
                    this.show_workflow_draft(window, cx);
                }))
        };
        let right = if draft.is_none() && !rows.is_empty() {
            new("wf-new").into_any_element()
        } else {
            div().into_any_element()
        };
        let top_bar = nv_top_bar(
            div()
                .text_size(px(TEXT_TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child(title)
                .into_any_element(),
            right,
            true,
            &t,
        );

        let content = if let Some(draft) = draft {
            self.workflow_editor(draft, &t, cx)
        } else if let Some(open) = self.state.workflow_details() {
            let mut list = div().flex_1().min_w_0().flex().flex_col().gap(px(8.0));
            for row in rows {
                let on = row.id == open.id;
                list = list.child(workflow_row(&row, on, &t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.state.flows.selected = Some(row.id.clone());
                        this.state.flows.removing = false;
                        cx.notify();
                    },
                )));
            }
            div()
                .max_w(px(1080.0))
                .flex()
                .items_start()
                .gap(px(20.0))
                .child(list)
                .child(self.workflow_card(open, &t, cx))
        } else {
            div().max_w(px(880.0)).child(nv_state_banner(
                NvStateKind::Empty,
                "No workflows yet",
                Some("Save steps your crew does again and again, then run them with one click.".into()),
                Some(
                    actions()
                        .child(new("wf-first"))
                        .child(
                            button("wf-example", "Add example", NvButtonVariant::Secondary, None, &t)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.create_sample_workflow();
                                    cx.notify();
                                })),
                        )
                        .into_any_element(),
                ),
                &t,
            ))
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
                "workflows-scroll",
                &self.workflows_scroll,
                content.w_full().mx_auto().px(px(28.0)).py(px(24.0)),
            ))
    }

    /// The open workflow: its steps, how the last run went, and what can be done with it.
    fn workflow_card(
        &self,
        flow: WorkflowDetails,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut steps = div().flex().flex_col().gap(px(14.0));
        for step in &flow.steps {
            let face = match &step.agent_id {
                Some(id) => self.crew_face(id, 28.0),
                None => nv_mascot(CrewId::Nomi, 28.0).into_any_element(),
            };
            steps = steps.child(step_row(step, face, t));
        }
        let last = div()
            .text_size(px(TEXT_META))
            .line_height(relative(1.5))
            .text_color(t.text_2)
            .child(flow.last);
        let heading = match flow.progress {
            RunProgress::Waiting => "So far",
            _ => "Result",
        };
        let result = flow.result.map(|text| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(section(heading, t))
                .child(
                    div()
                        .p(px(12.0))
                        .rounded(px(R_MD))
                        .bg(t.bg)
                        .text_size(px(TEXT_CONTROL))
                        .line_height(relative(1.5))
                        .text_color(t.text)
                        .child(text),
                )
        });

        let mut buttons = actions().flex_wrap();
        if self.state.flows.removing {
            buttons = buttons
                .child(
                    button("wf-remove-yes", "Remove", NvButtonVariant::Danger, None, t).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.state.remove_workflow();
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    button("wf-remove-no", "Keep", NvButtonVariant::Ghost, None, t).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.state.flows.removing = false;
                            cx.notify();
                        }),
                    ),
                );
        } else {
            match flow.progress {
                RunProgress::Idle => {
                    buttons = buttons.child(
                        button("wf-run", "Run now", NvButtonVariant::Primary, None, t)
                            .debug_selector(|| "run-workflow".into())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.run_workflow();
                                cx.notify();
                            })),
                    );
                    if let Some(on) = flow.scheduled {
                        let label = if on { "Turn off" } else { "Turn on" };
                        buttons = buttons.child(
                            button("wf-flip", label, NvButtonVariant::Secondary, None, t).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.state.flip_workflow_schedule();
                                    cx.notify();
                                }),
                            ),
                        );
                    }
                    if flow.can_edit {
                        buttons = buttons.child(
                            button("wf-edit", "Edit", NvButtonVariant::Secondary, None, t)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.state.edit_workflow();
                                    this.show_workflow_draft(window, cx);
                                })),
                        );
                    }
                    buttons = buttons.child(
                        button("wf-remove", "Remove", NvButtonVariant::Ghost, None, t).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.state.flows.removing = true;
                                cx.notify();
                            }),
                        ),
                    );
                }
                RunProgress::Running => {
                    buttons = buttons.child(
                        button("wf-stop", "Stop", NvButtonVariant::Secondary, None, t).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.state.stop_workflow();
                                cx.notify();
                            }),
                        ),
                    );
                }
                RunProgress::Waiting => {
                    for (id, label, variant, yes) in [
                        ("wf-yes", "Yes, continue", NvButtonVariant::Primary, true),
                        ("wf-no", "No, stop here", NvButtonVariant::Secondary, false),
                    ] {
                        buttons = buttons.child(button(id, label, variant, None, t).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.state.answer_workflow(yes);
                                cx.notify();
                            }),
                        ));
                    }
                }
            }
        }

        nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
            .debug_selector(|| "workflow-card".into())
            .w(px(360.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .text_size(px(TEXT_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(flow.name)
                    .child(
                        div()
                            .pt(px(4.0))
                            .text_size(px(TEXT_META))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(t.text_2)
                            .child(flow.when),
                    ),
            )
            .child(steps)
            .child(last)
            .children(result)
            .when(self.state.flows.removing, |card| {
                card.child(
                    div()
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.text)
                        .child("Remove this workflow? This cannot be undone."),
                )
            })
            .child(buttons)
    }

    /// By hand or on a schedule, and then how often and when.
    fn workflow_start(
        &self,
        draft: &WorkflowDraft,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let every = draft.schedule.map(|s| s.every);
        let monday = WorkflowEvery::Week { weekday: 0 };
        let weekday = match every {
            Some(WorkflowEvery::Week { weekday }) => Some(weekday),
            _ => None,
        };
        let track = nv_segmented_track(t)
            .w(px(300.0))
            .child(
                nv_segmented_option("wf-by-hand", "I press Run", None, every.is_none(), t)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.start_workflow_every(None, window, cx);
                    })),
            )
            .child(
                nv_segmented_option("wf-by-clock", "On a schedule", None, every.is_some(), t)
                    .debug_selector(|| "on-a-schedule".into())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if every.is_none() {
                            this.start_workflow_every(Some(monday), window, cx);
                        }
                    })),
            );
        let mut start = div().flex().flex_col().gap(px(10.0)).child(track);
        if every.is_none() {
            return start;
        }
        let chip = |label: &'static str, value: WorkflowEvery, on: bool, cx: &mut Context<Self>| {
            nv_choice_chip(format!("wf-every-{label}"), label, None, on, t).on_click(cx.listener(
                move |this, _, window, cx| this.start_workflow_every(Some(value), window, cx),
            ))
        };
        let week = weekday.is_some();
        start = start.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .child(chip("Every day", WorkflowEvery::Day, every == Some(WorkflowEvery::Day), cx))
                .child(chip("Every week", monday, week, cx))
                .child(chip(
                    "Every month",
                    WorkflowEvery::Month,
                    every == Some(WorkflowEvery::Month),
                    cx,
                ))
                .child(div().px(px(4.0)).text_size(px(TEXT_CONTROL)).text_color(t.text_2).child("at"))
                .child(div().w(px(90.0)).child(Input::new(&self.workflow_time_input))),
        );
        if let Some(weekday) = weekday {
            let mut days = div().flex().flex_wrap().gap(px(6.0));
            for (day, label) in (0u8..).zip(WEEKDAYS) {
                days = days.child(chip(
                    label,
                    WorkflowEvery::Week { weekday: day },
                    day == weekday,
                    cx,
                ));
            }
            start = start.child(days);
        }
        let first = if every == Some(WorkflowEvery::Month) {
            "It runs on the first day of the month. "
        } else {
            ""
        };
        start.child(
            div()
                .text_size(px(TEXT_META))
                .line_height(relative(1.5))
                .text_color(t.text_2)
                .child(format!(
                    "{first}Nomi must be open at that time. If it was closed, the workflow runs \
                     once when you open it again."
                )),
        )
    }

    fn workflow_editor(
        &self,
        draft: &WorkflowDraft,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut steps = list_card(t);
        for (index, (step, input)) in
            draft.steps.iter().zip(&self.workflow_step_inputs).enumerate()
        {
            let choosing = self.state.flows.choosing == Some(index);
            let who = nv_button(
                format!("wf-who-{index}"),
                self.state.crew_name(&step.agent_id),
                NvButtonVariant::Secondary,
                NvButtonSize::Sm,
                Some(IconName::ChevronDown),
                None,
                t,
            )
            .flex_shrink_0()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.flows.choosing = (!choosing).then_some(index);
                cx.notify();
            }));
            let remove = div()
                .id(SharedString::from(format!("wf-cut-{index}")))
                .flex_shrink_0()
                .p(px(6.0))
                .rounded(px(R_MD))
                .hover(|s| s.bg(t.surface_hover))
                .cursor_pointer()
                .child(Icon::new(IconName::Close).size(px(14.0)).text_color(t.text_2))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if index < this.workflow_step_inputs.len() {
                        this.workflow_step_inputs.remove(index);
                    }
                    this.state.remove_workflow_step(index);
                    cx.notify();
                }));
            let mut row = div()
                .p(px(12.0))
                .border_b_1()
                .border_color(t.border)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(self.crew_face(&step.agent_id, 28.0))
                        .child(div().flex_1().min_w_0().child(Input::new(input)))
                        .child(who)
                        .when(draft.steps.len() > 1, |d| d.child(remove)),
                );
            if choosing {
                let mut crew = div().flex().flex_wrap().gap(px(6.0));
                for member in self.state.overview.iter().flat_map(|o| &o.agents) {
                    let id = member.agent.id.clone();
                    crew = crew.child(
                        nv_choice_chip(
                            format!("wf-pick-{index}-{id}"),
                            member.agent.name.clone(),
                            None,
                            id == step.agent_id,
                            t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.set_workflow_crew(index, &id);
                            cx.notify();
                        })),
                    );
                }
                row = row.child(crew);
            }
            steps = steps.child(row);
        }
        steps = steps.child(
            div().p(px(12.0)).flex().child(
                button("wf-step", "Add a step", NvButtonVariant::Secondary, Some(IconName::Plus), t)
                    .debug_selector(|| "add-step".into())
                    .on_click(cx.listener(|this, _, window, cx| this.add_workflow_step(window, cx))),
            ),
        );

        let ask = list_card(t).child(nv_setting_row(
            "Ask me before the last step",
            Some("The last step starts only when you say yes.".into()),
            Switch::new("wf-ask")
                .checked(draft.ask)
                .on_click(cx.listener(|this, checked, _, cx| {
                    if let Some(draft) = &mut this.state.flows.draft {
                        draft.ask = *checked;
                    }
                    cx.notify();
                }))
                .into_any_element(),
            true,
            t,
        ));
        let buttons = actions()
            .child(
                button("wf-save", "Save workflow", NvButtonVariant::Primary, None, t)
                    .debug_selector(|| "save-workflow".into())
                    .on_click(cx.listener(|this, _, _, cx| this.save_workflow(cx))),
            )
            .child(
                button("wf-cancel", "Cancel", NvButtonVariant::Ghost, None, t).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.state.close_workflow_draft();
                        cx.notify();
                    }),
                ),
            );

        div()
            .max_w(px(800.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(field("Name", Input::new(&self.workflow_name_input), t))
            .child(section("When does it start?", t))
            .child(self.workflow_start(draft, t, cx))
            .child(section("Steps", t))
            .child(steps)
            .child(ask)
            .children(draft.error.clone().map(|error| {
                div()
                    .text_size(px(TEXT_CONTROL))
                    .text_color(t.danger)
                    .child(error)
            }))
            .child(buttons)
    }
}

fn workflow_row(row: &WorkflowRow, open: bool, t: &NomiTokens) -> Stateful<Div> {
    nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
        .id(SharedString::from(format!("wf-{}", row.id)))
        .w_full()
        .flex_shrink_0()
        .when(open, |d| d.border_color(t.accent))
        .hover(|s| s.bg(t.surface_hover))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    one_line(row.name.clone(), TEXT_CONTROL)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text),
                )
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .text_color(t.text_2)
                        .child(row.about.clone()),
                ),
        )
        .children(row.status.map(|status| status_text(status, t)))
}

fn status_text(status: &'static str, t: &NomiTokens) -> Div {
    div()
        .flex_shrink_0()
        .text_size(px(TEXT_META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(match status {
            "Next" | "Done" | "Off" => t.text_3,
            "Did not finish" => t.danger,
            _ => t.accent_text,
        })
        .child(status)
}

fn step_row(step: &StepRow, face: AnyElement, t: &NomiTokens) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(12.0))
        .child(div().flex_shrink_0().child(face))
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
                        .line_height(relative(1.4))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(step.text.clone()),
                )
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .text_color(t.text_2)
                        .child(step.who.clone()),
                ),
        )
        .children(step.state.map(|state| status_text(state, t)))
}
