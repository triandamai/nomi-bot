use gpui::{
    div, prelude::*, px, relative, uniform_list, AnyElement, Context, Div, FontWeight, IntoElement,
    SharedString, Window,
};
use gpui_component::input::Input;
use gpui_component::resizable::{h_resizable, resizable_panel};
use gpui_component::{Icon, IconName};
use nomibot_core::{PlanDetail, ProjectKind, TaskStatus};
use nomibot_engine::{RunState, RunTarget};

use super::organization::{actions, button, list_card, section, status_badge};
use crate::ds::blocks::{nv_mascot, nv_state_banner, NvStateKind};
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{nv_button, NvButtonSize, NvButtonVariant};
use crate::ds::shells::{nv_scroll_y_stretch, nv_top_bar};
use crate::ds::tokens::{
    CrewId, NomiTokens, R_LG, R_MD, R_SM, TEXT_BODY, TEXT_CONTROL, TEXT_META,
};
use crate::new_project::{home_folder, short_path};
use crate::organization::OrganizationTab;
use crate::state::DesktopAppState;
use crate::web_view::{WebTarget, CAN_SHOW};
use crate::workspace::{plan_action, plan_message, PlanAction, ResultTab};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn open_project(&mut self, project_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.open_project(project_id);
        self.project_input
            .update(cx, |input, cx| input.focus(window, cx));
        self.workspace_scroll.scroll_to_bottom();
        cx.notify();
    }

    pub fn submit_project_request(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.project_input.read(cx).value().to_string();
        if self.state.ask_project(&text) {
            self.project_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.workspace_scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    pub fn submit_plan_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.plan_step_input.read(cx).value().to_string();
        let Some(id) = self.state.open_draft().map(|p| p.plan.id.clone()) else {
            return;
        };
        if self.state.add_plan_step(&id, &title) {
            self.plan_step_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        cx.notify();
    }

    /// Opens, hides, or closes the system's web view to match the page.
    #[cfg(target_os = "macos")]
    pub fn sync_web_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.state.workspace.web.as_ref();
        let wanted = wanted.filter(|_| self.state.active_page == crate::state::NavPage::Project);
        if self.web_view.as_ref().map(|(target, _)| target) != wanted {
            let wanted = wanted.cloned();
            self.web_view = None;
            // Test windows have no system window to put a view in.
            if let Some(target) = wanted.filter(|_| !cfg!(test)) {
                match crate::web_view::native::open(&target, window, cx) {
                    Some(view) => self.web_view = Some((target, cx.new(|_| view))),
                    None => {
                        self.state.workspace.web = None;
                        self.state.status_banner =
                            Some("It could not be shown here. Open it in your browser.".into());
                    }
                }
            }
        }
        let on_top = self.state.web_is_on_top();
        if let Some((_, view)) = &self.web_view {
            if view.read(cx).visible() != on_top {
                view.update(cx, |view, _| if on_top { view.show() } else { view.hide() });
            }
        }
    }

    /// What is shown inside the page, with a way back.
    fn workspace_web(&self, target: &WebTarget, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let title = match target {
            WebTarget::Address(address) => address.clone(),
            WebTarget::Page { .. } => "index.html".into(),
            WebTarget::Media { file, .. } => file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
        };
        let outside = match target {
            WebTarget::Media { .. } => "Open in player",
            _ => "Open in browser",
        };
        let opened = target.clone();
        let bar = div()
            .flex_shrink_0()
            .w_full()
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(t.border)
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(TEXT_CONTROL))
                    .text_color(t.text_2)
                    .child(title),
            )
            .child(
                button("ws-web-reload", "Reload", NvButtonVariant::Ghost, None, t).on_click(
                    cx.listener(|this, _, _, cx| {
                        // Made again on the next draw.
                        #[cfg(target_os = "macos")]
                        {
                            this.web_view = None;
                        }
                        let _ = this;
                        cx.notify();
                    }),
                ),
            )
            .child(
                button("ws-web-outside", outside, NvButtonVariant::Ghost, None, t).on_click(
                    cx.listener(move |_, _, _, cx| match &opened {
                        WebTarget::Address(address) => cx.open_url(address),
                        WebTarget::Page { folder } => {
                            cx.open_with_system(&folder.join("index.html"))
                        }
                        WebTarget::Media { file, .. } => cx.open_with_system(file),
                    }),
                ),
            )
            .child(
                button("ws-web-close", "Close", NvButtonVariant::Secondary, None, t).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.state.workspace.web = None;
                        cx.notify();
                    }),
                ),
            );
        let space = div().flex_1().min_h_0().w_full();
        #[cfg(target_os = "macos")]
        let space = space.children(
            self.web_view
                .as_ref()
                .filter(|_| self.state.web_is_on_top())
                .map(|(_, view)| view.clone()),
        );
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(bar)
            .child(space)
    }

    pub fn render_workspace(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let body = if let Some(error) = self.state.organization.error.clone() {
            div()
                .p(px(28.0))
                .child(nv_state_banner(
                    NvStateKind::Error,
                    "This project could not load",
                    Some(error.into()),
                    Some(
                        button("ws-retry", "Try again", NvButtonVariant::Secondary, None, &t)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.refresh_organization();
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                    &t,
                ))
                .into_any_element()
        } else {
            h_resizable("project-split")
                .child(
                    resizable_panel()
                        .size(px(400.0))
                        .size_range(px(320.0)..px(640.0))
                        .child(self.workspace_chat(&t, cx)),
                )
                .child(
                    resizable_panel()
                        .size_range(px(320.0)..px(4000.0))
                        .child(self.workspace_result(&t, cx)),
                )
                .into_any_element()
        };
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .child(body)
    }

    fn workspace_chat(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let project = self.state.selected_project().map(|p| &p.project);
        let back = button(
            "ws-back",
            "",
            NvButtonVariant::Ghost,
            Some(IconName::ArrowLeft),
            t,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.close_organization_details();
            this.state.open_organization(OrganizationTab::Overview);
            cx.notify();
        }));
        let mut about: Vec<String> = Vec::new();
        if let Some(project) = project {
            about.extend(project.kind.map(kind_title).map(str::to_owned));
            let home = home_folder();
            let folder = project.folder.as_deref();
            about.extend(folder.map(|path| short_path(path, home.as_deref())));
        }
        let heading = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .truncate()
                    .text_size(px(TEXT_CONTROL))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(project.map(|p| p.name.clone()).unwrap_or_default()),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(TEXT_META))
                    .text_color(t.text_2)
                    .child(about.join(" · ")),
            );

        let mut thread = div()
            .w_full()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(16.0));
        if self.state.workspace.plans.is_empty() {
            thread = thread.child(nv_state_banner(
                NvStateKind::Empty,
                "What should we make first?",
                Some("Say it in your own words. You see the plan before anything starts. Mention someone with @ to ask just them.".into()),
                None,
                t,
            ));
        }
        let draft = self.state.open_draft().map(|p| p.plan.id.clone());
        for plan in &self.state.workspace.plans {
            let editable = draft.as_ref() == Some(&plan.plan.id);
            thread = thread.child(self.workspace_exchange(plan, editable, t, cx));
        }
        let decisions: Vec<_> = self
            .state
            .organization
            .overview
            .iter()
            .flat_map(|o| &o.decisions)
            .filter(|d| Some(&d.project_id) == self.state.organization.project_id.as_ref())
            .collect();
        if !decisions.is_empty() {
            let mut card = list_card(t);
            let last = decisions.len() - 1;
            for (index, decision) in decisions.into_iter().enumerate() {
                card = card.child(self.decision_row(
                    &self.with_project(decision),
                    index,
                    index == last,
                    t,
                    cx,
                ));
            }
            thread = thread.child(speech("Nomi", CrewId::Nomi, "This needs you.", t).child(card));
        }

        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(nv_top_bar(
                actions()
                    .w_full()
                    .min_w_0()
                    .child(back)
                    .child(heading)
                    .into_any_element(),
                div().into_any_element(),
                true,
                t,
            ))
            .child(nv_scroll_y_stretch(
                "workspace-chat",
                &self.workspace_scroll,
                thread,
            ))
            .child(
                div()
                    .flex_shrink_0()
                    .p(px(12.0))
                    .flex()
                    .items_end()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.project_input)),
                    )
                    .child(
                        nv_button(
                            "ws-send",
                            "Send",
                            NvButtonVariant::Primary,
                            NvButtonSize::Md,
                            None,
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_project_request(window, cx);
                        })),
                    ),
            )
    }

    /// One request with its plan and everyone's answers.
    fn workspace_exchange(
        &self,
        plan: &PlanDetail,
        editable: bool,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let asked = if plan.plan.description.is_empty() {
            &plan.plan.title
        } else {
            &plan.plan.description
        };
        let id = plan.plan.id.clone();
        let mut steps = list_card(t);
        for (index, step) in plan.steps.iter().enumerate() {
            let (name, crew) = self.step_owner(step);
            let mut row = div()
                .w_full()
                .min_h(px(44.0))
                .px(px(12.0))
                .py(px(8.0))
                .when(index > 0, |d| d.border_t_1().border_color(t.border))
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(nv_mascot(crew, 22.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(TEXT_CONTROL))
                                .text_color(t.text)
                                .child(step.task.title.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .text_color(t.text_2)
                                .child(name),
                        ),
                );
            if editable {
                if plan.steps.len() > 1 {
                    let id = id.clone();
                    row = row.child(
                        button(
                            SharedString::from(format!("ws-remove-{id}-{index}")),
                            "Remove",
                            NvButtonVariant::Ghost,
                            None,
                            t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.remove_plan_step(&id, index);
                            cx.notify();
                        })),
                    );
                }
            } else {
                row = row.child(status_badge(step.task.status, t));
            }
            steps = steps.child(row);
        }
        if editable {
            steps = steps.child(
                div()
                    .w_full()
                    .p(px(10.0))
                    .border_t_1()
                    .border_color(t.border)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.plan_step_input)),
                    )
                    .child(
                        button("ws-add-step", "Add", NvButtonVariant::Secondary, None, t).on_click(
                            cx.listener(|this, _, window, cx| this.submit_plan_step(window, cx)),
                        ),
                    ),
            );
        }

        let mut exchange = div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div().w_full().flex().justify_end().child(
                    div()
                        .max_w(relative(0.88))
                        .px(px(14.0))
                        .py(px(10.0))
                        .rounded(px(R_LG))
                        .bg(t.surface_2)
                        .text_size(px(TEXT_BODY))
                        .line_height(relative(1.5))
                        .text_color(t.text)
                        .child(asked.clone()),
                ),
            );
        for step in &plan.steps {
            let (name, crew) = self.step_owner(step);
            if let Some(problem) = &step.problem {
                exchange = exchange.child(speech(&name, crew, problem, t));
            } else if let Some(result) = &step.result {
                exchange = exchange.child(speech(&name, crew, result, t));
            }
        }
        let mut row = actions().flex_wrap();
        if let Some(action) = plan_action(plan.plan.status) {
            let (label, variant) = match action {
                PlanAction::Start => ("Start", NvButtonVariant::Primary),
                PlanAction::Stop => ("Stop", NvButtonVariant::Secondary),
                PlanAction::Continue => ("Continue", NvButtonVariant::Primary),
            };
            let id = id.clone();
            row = row.child(
                button(
                    SharedString::from(format!("ws-act-{id}")),
                    label,
                    variant,
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.act_on_plan(&id, action);
                    cx.notify();
                })),
            );
        }
        if plan.plan.status == TaskStatus::Failed {
            if let Some(agent_id) = DesktopAppState::stuck_agent(plan).map(str::to_owned) {
                row = row.child(
                    button(
                        SharedString::from(format!("ws-model-{id}")),
                        "Use another model",
                        NvButtonVariant::Secondary,
                        None,
                        t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.selected_agent_id = agent_id.clone();
                        this.open_model_picker_dialog(cx);
                    })),
                );
            }
        }
        exchange.child(
            speech("Nomi", CrewId::Nomi, plan_message(plan), t)
                .child(steps)
                .child(row),
        )
    }

    fn step_owner(&self, step: &nomibot_core::PlanStepView) -> (String, CrewId) {
        let crew = self
            .state
            .organization
            .overview
            .as_ref()
            .map_or(&[][..], |o| &o.crew);
        step.task
            .assignee
            .as_ref()
            .and_then(|a| crew.iter().find(|c| c.agent_id == a.participant_id))
            .map(|c| (c.name.clone(), CrewId::from_agent(&c.agent_id, &c.name)))
            .unwrap_or_else(|| ("Nobody yet".into(), CrewId::Nomi))
    }

    fn workspace_result(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let tab = self.state.workspace.tab;
        let code = self
            .state
            .selected_project()
            .and_then(|p| p.project.kind)
            .is_some_and(ProjectKind::is_code);
        let mut tabs = nv_segmented_track(t);
        for (id, label, value) in [
            ("ws-preview", "Preview", ResultTab::Preview),
            (
                "ws-files",
                if code { "Code" } else { "Files" },
                ResultTab::Files,
            ),
        ] {
            tabs = tabs.child(
                nv_segmented_option(id, label, None, tab == value, t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.state.show_result_tab(value);
                        cx.notify();
                    },
                )),
            );
        }
        let web = self.state.workspace.web.as_ref();
        let content = match (tab, web) {
            (ResultTab::Preview, Some(target)) => {
                self.workspace_web(target, t, cx).into_any_element()
            }
            (ResultTab::Preview, None) => nv_scroll_y_stretch(
                "workspace-preview",
                &self.organization_scroll,
                div()
                    .w_full()
                    .p(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .children(self.workspace_run(t, cx))
                    .child(self.workspace_preview(code, t, cx)),
            )
            .into_any_element(),
            (ResultTab::Files, _) => self.workspace_files(t, cx),
        };
        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .border_l_1()
            .border_color(t.border)
            .flex()
            .flex_col()
            .child(nv_top_bar(
                tabs.into_any_element(),
                div().into_any_element(),
                true,
                t,
            ))
            .child(content)
    }

    fn workspace_preview(&self, code: bool, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let org = &self.state.organization;
        if org.artifact.is_some() {
            return self.organization_artifact(t, cx);
        }
        let has_files = org
            .overview
            .iter()
            .flat_map(|o| &o.artifacts)
            .any(|a| Some(&a.project_id) == org.project_id.as_ref());
        if has_files {
            return self.file_list(org.project_id.as_deref(), 30, t, cx);
        }
        // The project itself is the result.
        if self.state.workspace.run_target.is_some() || self.state.workspace.run.is_some() {
            return div().into_any_element();
        }
        nv_state_banner(
            NvStateKind::Empty,
            "Nothing to show yet",
            Some(
                if code {
                    "Your crew's files are in the Code tab. When there is something to run, you can start it here."
                } else {
                    "The result shows here as soon as your crew has made it."
                }
                .into(),
            ),
            None,
            t,
        )
        .into_any_element()
    }

    pub fn scroll_console(&self) {
        let lines = self.state.workspace.run.as_ref().map_or(0, |r| r.lines.len());
        if lines > 0 {
            self.run_scroll
                .scroll_to_item(lines - 1, gpui::ScrollStrategy::Bottom);
        }
    }

    /// Starting what the crew built, and what it says while it runs.
    fn workspace_run(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Option<Div> {
        let workspace = &self.state.workspace;
        let run = workspace.run.as_ref();
        let running = run.is_some_and(|run| run.state == RunState::Running);
        if workspace.run_target.is_none() && run.is_none() {
            return None;
        }
        let mut buttons = actions().flex_wrap();
        let can_show = CAN_SHOW
            && (run.is_some_and(|run| run.address.is_some())
                || (!running && matches!(workspace.run_target, Some(RunTarget::Page(_)))));
        if can_show {
            buttons = buttons.child(
                button("ws-show", "Show here", NvButtonVariant::Primary, None, t).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.state.show_site();
                        cx.notify();
                    }),
                ),
            );
        }
        let outside = if can_show {
            NvButtonVariant::Secondary
        } else {
            NvButtonVariant::Primary
        };
        let (title, detail, command, script) = match &workspace.run_target {
            _ if running => ("Running", None, run.map(|r| r.command.clone()), None),
            Some(RunTarget::Command { command, script }) => (
                "Try it",
                Some("This runs your crew's code on this computer, with the same access as you."),
                Some(command.clone()),
                script.clone(),
            ),
            Some(RunTarget::Page(_)) => ("Try it", Some("Your crew's page is ready to open."), None, None),
            None => ("Try it", Some("There is nothing to run right now."), None, None),
        };
        if running {
            if let Some(address) = run.and_then(|run| run.address.clone()) {
                buttons = buttons.child(
                    button("ws-open-address", "Open in browser", outside, None, t)
                        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&address))),
                );
            }
            buttons = buttons.child(
                button("ws-stop", "Stop", NvButtonVariant::Secondary, None, t).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.state.stop_project();
                        cx.notify();
                    }),
                ),
            );
        } else if let Some(RunTarget::Page(page)) = workspace.run_target.clone() {
            buttons = buttons.child(
                button("ws-open-page", "Open in browser", outside, None, t)
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&page))),
            );
        } else if workspace.run_target.is_some() {
            buttons = buttons.child(
                button("ws-run", "Run", NvButtonVariant::Primary, None, t).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.state.run_project();
                        cx.notify();
                    },
                )),
            );
        }
        let small = |text: String| {
            div()
                .w_full()
                .text_size(px(TEXT_META))
                .text_color(t.text_2)
                .child(text)
        };
        let mut card = list_card(t).child(
            div()
                .w_full()
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(TEXT_BODY))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(title),
                )
                .children(detail.map(|text| small(text.to_owned())))
                .children(command.map(|command| {
                    div()
                        .w_full()
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(R_SM))
                        .bg(t.surface_2)
                        .font_family("monospace")
                        .text_size(px(TEXT_META))
                        .text_color(t.text)
                        .child(command)
                }))
                .children(script.map(|script| small(format!("The project says this does: {script}"))))
                .child(buttons),
        );
        if let Some(run) = run {
            let ended = match run.state {
                RunState::Running => "Console",
                RunState::Finished => "Console · finished",
                RunState::Failed => "Console · stopped with a problem",
                RunState::Stopped => "Console · stopped",
            };
            let console = if run.lines.is_empty() {
                small("Nothing written yet.".into()).into_any_element()
            } else {
                let ink = t.text;
                uniform_list(
                    "workspace-console",
                    run.lines.len(),
                    cx.processor(move |this, range: std::ops::Range<usize>, _, _| {
                        let lines = this.state.workspace.run.as_ref().map(|run| &run.lines);
                        range
                            .filter_map(|index| lines?.get(index).cloned())
                            .map(|line| {
                                div()
                                    .h(px(20.0))
                                    .whitespace_nowrap()
                                    .text_color(ink)
                                    .child(line)
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .with_horizontal_sizing_behavior(gpui::ListHorizontalSizingBehavior::Unconstrained)
                .track_scroll(self.run_scroll.clone())
                .w_full()
                .h(px(260.0))
                .font_family("monospace")
                .text_size(px(TEXT_META))
                .into_any_element()
            };
            card = card.child(
                div()
                    .w_full()
                    .p(px(16.0))
                    .border_t_1()
                    .border_color(t.border)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(section(ended, t))
                    .child(console),
            );
        }
        Some(div().w_full().flex_shrink_0().child(card))
    }

    fn workspace_files(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let workspace = &self.state.workspace;
        let banner = |kind, title: &'static str, detail: String| {
            div()
                .p(px(24.0))
                .child(nv_state_banner(kind, title, Some(detail.into()), None, t))
                .into_any_element()
        };
        if let Some(error) = &workspace.files_error {
            return banner(
                NvStateKind::Error,
                "The files could not be shown",
                error.clone(),
            );
        }
        if workspace.files.files.is_empty() {
            let has_folder = self
                .state
                .selected_project()
                .is_some_and(|p| p.project.folder.is_some());
            return banner(
                NvStateKind::Empty,
                "No files yet",
                if has_folder {
                    "Files show up here as your crew makes them.".into()
                } else {
                    "This project was made before projects had their own folder.".into()
                },
            );
        }
        let list = uniform_list(
            "workspace-file-list",
            workspace.files.files.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let t = NomiTokens::for_mode(this.state.dark_mode);
                let workspace = &this.state.workspace;
                let open = workspace.file.as_ref().map(|f| f.path.clone());
                range
                    .filter_map(|index| {
                        let path = workspace.files.files.get(index)?.clone();
                        let selected = open.as_ref() == Some(&path);
                        Some(
                            div()
                                .id(("ws-file", index))
                                .w_full()
                                .h(px(32.0))
                                .px(px(10.0))
                                .rounded(px(R_SM))
                                .when(selected, |d| d.bg(t.surface_2))
                                .hover(|s| s.bg(t.surface_hover))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Icon::new(IconName::File)
                                        .size(px(13.0))
                                        .flex_shrink_0()
                                        .text_color(t.text_3),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(TEXT_CONTROL))
                                        .text_color(t.text)
                                        .child(path.clone()),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.open_project_file(&path);
                                    cx.notify();
                                })),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0();

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .child(
                div()
                    .w(px(220.0))
                    .flex_shrink_0()
                    .h_full()
                    .p(px(8.0))
                    .border_r_1()
                    .border_color(t.border)
                    .flex()
                    .flex_col()
                    .child(list)
                    .when(workspace.files.truncated, |d| {
                        d.child(
                            div()
                                .p(px(8.0))
                                .text_size(px(TEXT_META))
                                .text_color(t.text_2)
                                .child("There are more files in the folder."),
                        )
                    }),
            )
            .child(self.workspace_file(t, cx))
            .into_any_element()
    }

    fn workspace_file(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let panel = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col();
        let note = |text: &'static str| {
            div()
                .p(px(16.0))
                .text_size(px(TEXT_CONTROL))
                .text_color(t.text_2)
                .child(text)
        };
        let Some(file) = &self.state.workspace.file else {
            return panel.child(note("Choose a file to read it."));
        };
        let path = file.path.clone();
        let panel = panel.child(
            div()
                .flex_shrink_0()
                .w_full()
                .px(px(16.0))
                .py(px(8.0))
                .border_b_1()
                .border_color(t.border)
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(TEXT_CONTROL))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text)
                        .child(path.clone()),
                )
                .child(
                    button(
                        "ws-ask-file",
                        "Ask about this file",
                        NvButtonVariant::Ghost,
                        None,
                        t,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let start = format!("In {path}, ");
                        this.project_input.update(cx, |input, cx| {
                            input.set_value(start, window, cx);
                            input.focus(window, cx);
                        });
                        cx.notify();
                    })),
                ),
        );
        let Some(text) = &file.text else {
            return panel.child(note("This file is not text. Open its folder to see it."));
        };
        let lines: std::rc::Rc<Vec<SharedString>> = std::rc::Rc::new(
            text.lines()
                .map(|line| SharedString::from(line.replace('\t', "    ")))
                .collect(),
        );
        let (number, ink) = (t.text_3, t.text);
        panel
            .child(
                uniform_list("workspace-code", lines.len(), move |range, _, _| {
                    range
                        .filter_map(|index| {
                            Some(
                                div()
                                    .h(px(20.0))
                                    .flex()
                                    .whitespace_nowrap()
                                    .child(
                                        div()
                                            .w(px(52.0))
                                            .flex_shrink_0()
                                            .pr(px(14.0))
                                            .text_right()
                                            .text_color(number)
                                            .child((index + 1).to_string()),
                                    )
                                    .child(div().text_color(ink).child(lines.get(index)?.clone())),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .with_horizontal_sizing_behavior(gpui::ListHorizontalSizingBehavior::Unconstrained)
                .flex_1()
                .min_h_0()
                .py(px(10.0))
                .font_family("monospace")
                .text_size(px(TEXT_META)),
            )
            .when(file.truncated, |d| {
                d.child(note(
                    "This is the beginning. The whole file is in the project folder.",
                ))
            })
    }
}

fn kind_title(kind: ProjectKind) -> &'static str {
    match kind {
        ProjectKind::Game => "Game",
        ProjectKind::App => "App",
        ProjectKind::Website => "Website",
        ProjectKind::Software => "Software",
        ProjectKind::Presentation => "Presentation",
        ProjectKind::Video => "Video",
        ProjectKind::Design => "Design",
        ProjectKind::Document => "Document",
    }
}

/// Something a crew member says, with room for a card below it.
fn speech(name: &str, crew: CrewId, text: &str, t: &NomiTokens) -> Div {
    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(nv_mascot(crew, 22.0))
                .child(
                    div()
                        .text_size(px(TEXT_CONTROL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(name.to_owned()),
                ),
        )
        .child(
            div()
                .w_full()
                .rounded(px(R_MD))
                .text_size(px(TEXT_BODY))
                .line_height(relative(1.5))
                .text_color(t.text)
                .child(text.to_owned()),
        )
}
