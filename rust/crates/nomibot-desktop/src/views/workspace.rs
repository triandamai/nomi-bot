use gpui::{
    div, prelude::*, px, relative, uniform_list, AnyElement, Context, Div, FontWeight, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, SharedString, Window,
};
use gpui_component::input::Input;
use gpui_component::tooltip::Tooltip;
use gpui_component::{Icon, IconName};
use nomibot_core::{
    DecisionKind, PendingDecision, PlanDetail, PlanStepView, ProjectKind, SlidePart, TaskStatus,
};
use nomibot_engine::{RunState, RunTarget};

use super::organization::{actions, button, list_card, section};
use crate::ds::blocks::{nv_mascot, nv_state_banner, NvStateKind};
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{nv_button, nv_choice_chip, NvButtonSize, NvButtonVariant};
use crate::ds::shells::nv_scroll_y_stretch;
use crate::ds::tokens::{
    FONT_CODE, CrewId, NomiTokens, R_LG, R_PILL, R_SM, R_XS, TEXT_BODY, TEXT_CONTROL, TEXT_META, TEXT_TITLE,
};
use crate::new_project::{home_folder, short_path};
use crate::organization::OrganizationTab;
use crate::state::DesktopAppState;
use crate::web_view::{WebTarget, CAN_SHOW};
use crate::workspace::{
    plan_action, plan_message, role_tag, short_answer, step_label, step_title, ResultStatus, ResultTab,
};
use crate::NomiBotApp;

/// The chat can be this wide, as long as the result keeps its own room.
const MIN_CHAT: f32 = 320.0;
const MAX_CHAT: f32 = 640.0;
const MIN_RESULT: f32 = 520.0;
const SPLIT_WIDTH: f32 = 14.0;
/// Below this the slide itself needs the width more than the list of slides.
const ROOM_FOR_SLIDE_LIST: f32 = 780.0;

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

    pub fn submit_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.changes_input.read(cx).value().to_string();
        if self.state.send_changes(&text) {
            self.changes_input
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.workspace_scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    pub fn start_changes(&mut self, artifact_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.workspace.changing = Some(artifact_id.to_owned());
        self.changes_input
            .update(cx, |input, cx| input.focus(window, cx));
        self.workspace_scroll.scroll_to_bottom();
        cx.notify();
    }

    /// Keeps both sides usable at any window size.
    fn set_chat_width(&mut self, width: f32, window: &Window, cx: &mut Context<Self>) {
        let widest = (f32::from(window.viewport_size().width) - MIN_RESULT).min(MAX_CHAT);
        self.chat_width = width.clamp(MIN_CHAT, widest.max(MIN_CHAT));
        cx.notify();
    }

    pub fn render_workspace(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        if let Some(error) = self.state.organization.error.clone() {
            return panel(&t).flex_1().p(px(28.0)).child(nv_state_banner(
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
            ));
        }
        let widest = (f32::from(window.viewport_size().width) - MIN_RESULT).max(MIN_CHAT);
        let width = self.chat_width.min(widest);
        let room = f32::from(window.viewport_size().width) - width;
        let active = self.chat_drag.is_some() || self.split_focus.is_focused(window);
        let bar = div()
            .id("ws-split")
            .debug_selector(|| "split".into())
            .track_focus(&self.split_focus)
            .tab_index(0)
            .w(px(SPLIT_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor_col_resize()
            .group("split")
            .child(
                div()
                    .w(px(4.0))
                    .h(px(44.0))
                    .rounded(px(R_PILL))
                    .bg(if active { t.accent } else { t.border_strong })
                    .group_hover("split", |s| s.bg(t.accent)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.chat_drag = Some((f32::from(event.position.x), this.chat_width));
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let step = match event.keystroke.key.as_str() {
                    "left" => -24.0,
                    "right" => 24.0,
                    _ => return,
                };
                this.set_chat_width(this.chat_width + step, window, cx);
                cx.stop_propagation();
            }));
        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                let Some((from, width)) = this.chat_drag else {
                    return;
                };
                if event.pressed_button == Some(MouseButton::Left) {
                    this.set_chat_width(width + f32::from(event.position.x) - from, window, cx);
                } else {
                    this.chat_drag = None;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.chat_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .child(
                panel(&t)
                    .debug_selector(|| "chat".into())
                    .w(px(width))
                    .flex_shrink_0()
                    .child(self.workspace_header(&t, cx))
                    .child(nv_scroll_y_stretch(
                        "workspace-chat",
                        &self.workspace_scroll,
                        self.workspace_thread(&t, cx),
                    ))
                    .child(self.workspace_composer(&t, cx)),
            )
            .child(bar)
            .child(
                panel(&t)
                    .debug_selector(|| "result".into())
                    .flex_1()
                    .children(self.workspace_result(room >= ROOM_FOR_SLIDE_LIST, &t, cx)),
            )
    }

    fn workspace_header(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let project = self.state.selected_project().map(|p| &p.project);
        let mut about: Vec<String> = Vec::new();
        if let Some(project) = project {
            about.extend(project.kind.map(kind_title).map(str::to_owned));
            let home = home_folder();
            let folder = project.folder.as_deref();
            about.extend(folder.map(|path| short_path(path, home.as_deref())));
        }
        let mut heading = div().flex_1().min_w_0().flex().flex_col().child(
            one_line()
                .text_size(px(TEXT_TITLE))
                .font_weight(FontWeight::BOLD)
                .text_color(t.text)
                .child(project.map(|p| p.name.clone()).unwrap_or_default()),
        );
        if !about.is_empty() {
            heading = heading.child(
                one_line()
                    .text_size(px(TEXT_META))
                    .text_color(t.text_2)
                    .child(about.join(" · ")),
            );
        }
        panel_header(t)
            .child(
                button("ws-back", "", NvButtonVariant::Ghost, Some(IconName::ArrowLeft), t)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.close_organization_details();
                        this.state.open_organization(OrganizationTab::Overview);
                        cx.notify();
                    })),
            )
            .child(heading)
    }

    fn workspace_thread(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let workspace = &self.state.workspace;
        let mut thread = div()
            .w_full()
            .px(px(16.0))
            .py(px(18.0))
            .flex()
            .flex_col()
            .gap(px(18.0));
        if workspace.plans.is_empty() {
            thread = thread.child(self.says_nomi(
                "What should we make first? Say it in your own words, and the crew starts.",
                t,
            ));
        }
        let draft = self.state.open_draft().map(|p| p.plan.id.clone());
        let last = workspace.plans.len().saturating_sub(1);
        for (index, plan) in workspace.plans.iter().enumerate() {
            let editable = draft.as_ref() == Some(&plan.plan.id);
            thread = thread.child(self.workspace_exchange(plan, editable, index == last, t, cx));
        }
        for (index, decision) in self.state.open_questions().into_iter().enumerate() {
            thread = thread.child(self.workspace_decision(index, decision, t, cx));
        }
        if workspace.changing.is_some() {
            thread = thread.child(
                self.says_nomi("What should change? This version is kept.", t)
                    .child(
                        div()
                            .w_full()
                            .child(Input::new(&self.changes_input)),
                    )
                    .child(
                        actions()
                            .child(
                                button("ws-send-changes", "Send to the crew", NvButtonVariant::Primary, None, t)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_changes(window, cx);
                                    })),
                            )
                            .child(
                                button("ws-cancel-changes", "Cancel", NvButtonVariant::Ghost, None, t)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.workspace.changing = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }
        thread
    }

    /// Everyone who can be asked. Choosing someone goes back to writing.
    fn ask_choices(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let asked = self.state.asked_member().map(|member| member.agent_id);
        let members = self.state.project_members().into_iter();
        let mut choices = vec![("The whole crew".to_owned(), None)];
        choices.extend(members.map(|member| (member.name, Some(member.agent_id))));
        let mut list = div()
            .w_full()
            .pb(px(8.0))
            .border_b_1()
            .border_color(t.border)
            .flex()
            .flex_wrap()
            .gap(px(6.0));
        for (index, (name, agent_id)) in choices.into_iter().enumerate() {
            let on = agent_id == asked;
            let selector = format!("ask-{name}");
            list = list.child(
                nv_choice_chip(format!("ws-ask-{index}"), name, None, on, t)
                    .debug_selector(|| selector)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.state.ask_only(agent_id.clone());
                        this.project_input
                            .update(cx, |input, cx| input.focus(window, cx));
                        cx.notify();
                    })),
            );
        }
        list
    }

    fn workspace_composer(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let asked = self.state.asked_member();
        div()
            .debug_selector(|| "composer".into())
            .flex_shrink_0()
            .mx(px(12.0))
            .mb(px(12.0))
            .p(px(10.0))
            .rounded(px(R_LG))
            .border_1()
            .border_color(t.border_strong)
            .bg(t.surface)
            .flex()
            .flex_col()
            .gap(px(6.0))
            // Enter sends. The field would add a line instead.
            .capture_action(cx.listener(|this, _: &gpui_component::input::Enter, window, cx| {
                this.submit_project_request(window, cx);
                cx.stop_propagation();
            }))
            .when(self.state.workspace.choosing, |d| d.child(self.ask_choices(t, cx)))
            .child(Input::new(&self.project_input).appearance(false))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        nv_button(
                            "ws-ask-whom",
                            asked.as_ref().map_or_else(
                                || "Ask the whole crew".to_owned(),
                                |member| format!("Ask only {}", member.name),
                            ),
                            NvButtonVariant::Ghost,
                            NvButtonSize::Sm,
                            None,
                            Some(IconName::ChevronDown),
                            t,
                        )
                        .debug_selector(|| "ask-whom".into())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.workspace.choosing = !this.state.workspace.choosing;
                            cx.notify();
                        })),
                    )
                    .child(
                        nv_button(
                            "ws-send",
                            "",
                            NvButtonVariant::Primary,
                            NvButtonSize::Lg,
                            Some(IconName::ArrowUp),
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_project_request(window, cx);
                        })),
                    ),
            )
    }

    /// Something that waits for the person, asked by whoever needs it.
    fn workspace_decision(
        &self,
        index: usize,
        decision: PendingDecision,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let (question, detail, yes, no) = match &decision.kind {
            // Not asked here. See `open_questions`.
            DecisionKind::Artifact { .. } => return div(),
            DecisionKind::Tool { tool_name, .. } => (
                format!("May I use {}?", tool_name.replace('_', " ")),
                decision.title.clone(),
                "Allow",
                "No",
            ),
            DecisionKind::AutomationRun { .. } => (
                "May this run now?".to_owned(),
                decision.title.clone(),
                "Run",
                "No",
            ),
        };
        let agree = decision.clone();
        let row = actions().flex_wrap().child(
            button(
                SharedString::from(format!("ws-yes-{index}")),
                yes,
                NvButtonVariant::Primary,
                None,
                t,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.decide(&agree, true);
                cx.notify();
            })),
        )
        .child(
            button(
                SharedString::from(format!("ws-no-{index}")),
                no,
                NvButtonVariant::Secondary,
                None,
                t,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.decide(&decision, false);
                cx.notify();
            })),
        );
        div()
            .debug_selector(|| "decision".into())
            .w_full()
            .flex_shrink_0()
            .p(px(14.0))
            .rounded(px(R_LG))
            .border_1()
            .border_color(t.accent)
            .bg(t.surface)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .w_full()
                    .text_size(px(TEXT_BODY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(question),
            )
            .child(
                div()
                    .w_full()
                    .text_size(px(TEXT_CONTROL))
                    .text_color(t.text_2)
                    .child(detail),
            )
            .child(row)
    }

    /// One request with its plan and everyone's answers.
    fn workspace_exchange(
        &self,
        plan: &PlanDetail,
        editable: bool,
        newest: bool,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let asked = if plan.plan.description.is_empty() {
            &plan.plan.title
        } else {
            &plan.plan.description
        };
        let status = plan.plan.status;
        let mut exchange = div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(
                // A column, because words in a row shrink to one letter a line.
                div()
                    .w_full()
                    .pl(relative(0.12))
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(
                        div()
                            .debug_selector(|| "request".into())
                            .max_w_full()
                            .px(px(14.0))
                            .py(px(11.0))
                            .rounded(px(R_LG))
                            .bg(t.surface_2)
                            .border_1()
                            .border_color(t.border)
                            .text_size(px(TEXT_BODY))
                            .line_height(relative(1.5))
                            .text_color(t.text)
                            .child(asked.clone()),
                    ),
            );

        let steps = self.workspace_steps(plan, editable, t, cx);
        if status == TaskStatus::Failed {
            // The one who stopped says why. Then Nomi asks what to do.
            let stopped = plan.steps.iter().find(|s| s.problem.is_some());
            let speaker = match stopped {
                Some(step) => {
                    let why = step.problem.as_deref().unwrap_or_default();
                    self.says_step(step, &format!("I had to stop. {why}"), t)
                }
                None => self.says_nomi("The work had to stop.", t),
            };
            exchange = exchange.child(speaker.child(steps));
        } else {
            exchange = exchange.child(
                self.says_nomi(
                    if self.state.waits_its_turn(&plan.plan.id) {
                        "Got it. The crew starts this when the work above is done."
                    } else {
                        plan_message(plan)
                    },
                    t,
                )
                .child(steps),
            );
        }
        for step in &plan.steps {
            if let Some(answer) = self.workspace_answer(step, t, cx) {
                exchange = exchange.child(answer);
            }
        }
        if let Some(choices) = self.workspace_choices(plan, newest, t, cx) {
            exchange = exchange.child(choices);
        }
        exchange
    }

    fn workspace_steps(
        &self,
        plan: &PlanDetail,
        editable: bool,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = plan.plan.id.clone();
        let mut card = list_card(t);
        for (index, step) in plan.steps.iter().enumerate() {
            let (name, _, crew) = self.step_owner(step);
            let mut row = div()
                .w_full()
                .min_h(px(48.0))
                .pl(px(12.0))
                .pr(px(8.0))
                .py(px(6.0))
                .when(index > 0, |d| d.border_t_1().border_color(t.border))
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(nv_mascot(crew, 24.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .w_full()
                                .text_size(px(TEXT_BODY))
                                .text_color(t.text)
                                .child(step_title(plan, step).to_owned()),
                        )
                        .child(
                            div()
                                .w_full()
                                .truncate()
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
                            "",
                            NvButtonVariant::Ghost,
                            Some(IconName::Close),
                            t,
                        )
                        .tooltip(|window, cx| Tooltip::new("Remove this step").build(window, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.remove_plan_step(&id, index);
                            cx.notify();
                        })),
                    );
                }
            } else {
                let (label, tone) = if self.state.waits_its_turn(&id) {
                    ("Next", TaskStatus::Pending)
                } else {
                    step_label(step)
                };
                row = row.child(step_chip(label, tone, t));
            }
            card = card.child(row);
        }
        if editable {
            card = card.child(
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
        let mut block = div().w_full().flex().flex_col().gap(px(10.0));
        if plan.plan.status != TaskStatus::Pending {
            let mut bar = div().w_full().flex().gap(px(6.0));
            for step in &plan.steps {
                let done = step.task.status == TaskStatus::Succeeded;
                bar = bar.child(
                    div()
                        .flex_1()
                        .h(px(6.0))
                        .rounded(px(R_PILL))
                        .bg(if done { t.accent } else { t.surface_2 }),
                );
            }
            block = block.child(bar);
        }
        block.child(card)
    }

    fn workspace_answer(
        &self,
        step: &PlanStepView,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let result = step.result.as_deref()?.trim();
        // The file itself is on the right, so its text is not repeated here.
        let made = step.deliverable.as_ref().and_then(|d| d.artifact_id.clone());
        if let Some(artifact_id) = made {
            let id = SharedString::from(format!("ws-made-{}", step.task.id));
            return Some(
                self.says_step(step, "It’s ready. Have a look at it on the right.", t)
                    .child(actions().child(
                        button(id, "Show it", NvButtonVariant::Secondary, None, t).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.state.open_artifact(&artifact_id);
                                this.state.show_result_tab(ResultTab::Preview);
                                cx.notify();
                            }),
                        ),
                    )),
            );
        }
        if result.is_empty() {
            return None;
        }
        let short = short_answer(result);
        let opened = self.state.workspace.opened_answers.contains(&step.task.id);
        let text = short.as_deref().filter(|_| !opened).unwrap_or(result);
        let mut answer = self.says_step(step, text, t);
        if short.is_some() {
            let id = step.task.id.clone();
            answer = answer.child(actions().child(
                button(
                    SharedString::from(format!("ws-more-{id}")),
                    if opened { "Show less" } else { "Show all" },
                    NvButtonVariant::Ghost,
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let open = &mut this.state.workspace.opened_answers;
                    if !open.remove(&id) {
                        open.insert(id.clone());
                    }
                    cx.notify();
                })),
            ));
        }
        Some(answer)
    }

    /// What the person can do next with a plan.
    fn workspace_choices(
        &self,
        plan: &PlanDetail,
        newest: bool,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let id = plan.plan.id.clone();
        let next = plan_action(plan.plan.status);
        let act = |label: &'static str, variant, cx: &mut Context<Self>| {
            let plan_id = id.clone();
            nv_button(
                SharedString::from(format!("ws-act-{id}")),
                label,
                variant,
                NvButtonSize::Lg,
                None,
                None,
                t,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(action) = next {
                    this.state.act_on_plan(&plan_id, action);
                }
                cx.notify();
            }))
        };
        let copy = |label: &'static str, start: bool, cx: &mut Context<Self>| {
            let plan_id = id.clone();
            nv_button(
                SharedString::from(format!("ws-copy-{id}")),
                label,
                NvButtonVariant::Secondary,
                NvButtonSize::Lg,
                None,
                None,
                t,
            )
            .w_full()
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.state.copy_plan(&plan_id, start) {
                    this.workspace_scroll.scroll_to_bottom();
                }
                cx.notify();
            }))
        };
        let list = || div().w_full().flex().flex_col().gap(px(8.0));
        match plan.plan.status {
            TaskStatus::Pending => {
                let mut row =
                    actions().child(act("Start", NvButtonVariant::Primary, cx));
                if self.state.can_undo_plan(&id) {
                    let plan_id = id.clone();
                    row = row.child(
                        nv_button(
                            "ws-undo",
                            "Undo changes",
                            NvButtonVariant::Ghost,
                            NvButtonSize::Lg,
                            None,
                            None,
                            t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.undo_plan_changes(&plan_id);
                            cx.notify();
                        })),
                    );
                }
                Some(row)
            }
            TaskStatus::InProgress => Some(actions().child(act(
                "Stop",
                NvButtonVariant::Secondary,
                cx,
            ))),
            TaskStatus::Failed => {
                let mut choices = list().child(
                    act("Try again", NvButtonVariant::Primary, cx).w_full(),
                );
                if let Some(agent_id) = DesktopAppState::stuck_agent(plan).map(str::to_owned) {
                    choices = choices.child(
                        nv_button(
                            SharedString::from(format!("ws-model-{id}")),
                            "Use another model",
                            NvButtonVariant::Secondary,
                            NvButtonSize::Lg,
                            None,
                            None,
                            t,
                        )
                        .w_full()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.selected_agent_id = agent_id.clone();
                            this.open_model_picker_dialog(cx);
                        })),
                    );
                }
                Some(
                    self.says_nomi(plan_message(plan), t)
                        .child(choices.child(copy("Change the plan", false, cx))),
                )
            }
            TaskStatus::Cancelled => Some(
                list()
                    .child(
                        act(
                            "Continue where we left off",
                            NvButtonVariant::Primary,
                            cx,
                        )
                        .w_full(),
                    )
                    .child(copy("Change the plan", false, cx)),
            ),
            TaskStatus::Succeeded if newest && self.state.open_questions().is_empty() => Some(
                self.says_nomi("What next? Ask for a change below, or pick one.", t)
                    .child(
                        list().child(copy("Do this again", true, cx)).child(
                            nv_button(
                                "ws-new-project",
                                "Start a different project",
                                NvButtonVariant::Secondary,
                                NvButtonSize::Lg,
                                None,
                                None,
                                t,
                            )
                            .w_full()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_new_project(window, cx);
                            })),
                        ),
                    ),
            ),
            TaskStatus::Succeeded => None,
        }
    }

    /// Name, role, and look of whoever does a step.
    fn step_owner(&self, step: &PlanStepView) -> (String, Option<String>, CrewId) {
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
            .map(|c| {
                let look = CrewId::from_agent(&c.agent_id, &c.name);
                (c.name.clone(), role_tag(&c.name, &c.title), look)
            })
            .unwrap_or_else(|| ("Nobody yet".into(), None, CrewId::Nomi))
    }

    fn says_nomi(&self, text: &str, t: &NomiTokens) -> Div {
        speech(
            "Nomi",
            Some(CrewId::Nomi.role_hint().to_owned()),
            CrewId::Nomi,
            text,
            t,
        )
    }

    fn says_step(&self, step: &PlanStepView, text: &str, t: &NomiTokens) -> Div {
        let (name, role, crew) = self.step_owner(step);
        speech(&name, role, crew, text, t)
    }

    fn workspace_result(&self, roomy: bool, t: &NomiTokens, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let tab = self.state.workspace.tab;
        let kind = self.state.selected_project().and_then(|p| p.project.kind);
        let code = kind.is_some_and(ProjectKind::is_code);
        let mut tabs = nv_segmented_track(t);
        for (id, label, icon, value) in [
            ("ws-preview", "Preview", IconName::Eye, ResultTab::Preview),
            (
                "ws-files",
                if code { "Code" } else { "Files" },
                if code { IconName::SquareTerminal } else { IconName::File },
                ResultTab::Files,
            ),
        ] {
            tabs = tabs.child(
                nv_segmented_option(id, label, Some(icon), tab == value, t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.state.show_result_tab(value);
                        cx.notify();
                    },
                )),
            );
        }
        let status = self.state.result_status().map(|status| match status {
            ResultStatus::WaitingForYou => step_chip("Waiting for you", TaskStatus::InProgress, t),
            ResultStatus::Working => step_chip("Updates as it’s made", TaskStatus::InProgress, t),
            ResultStatus::Paused => step_chip("Paused", TaskStatus::Failed, t),
            ResultStatus::Stopped => step_chip("Stopped", TaskStatus::Pending, t),
            ResultStatus::Done => step_chip("Done", TaskStatus::Succeeded, t),
        });
        let header = panel_header(t)
            .justify_between()
            .child(div().flex_shrink_0().child(tabs))
            .children(status);
        let web = self.state.workspace.web.as_ref();
        let slides = self
            .state
            .organization
            .artifact
            .as_ref()
            .filter(|open| !open.slides.is_empty());
        let content = match (tab, web) {
            (ResultTab::Files, _) => self.workspace_files(code, t, cx),
            (ResultTab::Preview, Some(target)) => {
                self.workspace_web(target, t, cx).into_any_element()
            }
            (ResultTab::Preview, None) if roomy && slides.is_some() => {
                self.workspace_slides(t, cx).into_any_element()
            }
            (ResultTab::Preview, None) if self.has_nothing_to_show() => {
                let (title, text) = coming(kind, self.state.result_status());
                nothing_yet(title, text, t).into_any_element()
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
                    .children(self.workspace_preview(t, cx)),
            )
            .into_any_element(),
        };
        vec![header.into_any_element(), content]
    }

    fn has_project_artifacts(&self) -> bool {
        let org = &self.state.organization;
        org.overview
            .iter()
            .flat_map(|o| &o.artifacts)
            .any(|a| Some(&a.project_id) == org.project_id.as_ref())
    }

    fn has_nothing_to_show(&self) -> bool {
        let workspace = &self.state.workspace;
        self.state.organization.artifact.is_none()
            && workspace.run_target.is_none()
            && workspace.run.is_none()
            && !self.has_project_artifacts()
    }

    fn workspace_preview(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Option<AnyElement> {
        let org = &self.state.organization;
        if org.artifact.is_some() {
            return Some(self.organization_artifact(t, cx));
        }
        self.has_project_artifacts()
            .then(|| self.file_list(org.project_id.as_deref(), 30, t, cx))
    }

    /// Every slide by name, and the chosen one.
    fn workspace_slides(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let Some(open) = &self.state.organization.artifact else {
            return div();
        };
        let mut names = div().w_full().p(px(10.0)).flex().flex_col().gap(px(4.0)).child(
            div().px(px(8.0)).pb(px(4.0)).child(section("Slides", t)),
        );
        for (index, slide) in open.slides.iter().enumerate() {
            let title = slide.iter().find_map(|part| match part {
                SlidePart::Heading(_, text) | SlidePart::Text(text) => Some(text.clone()),
                _ => None,
            });
            let chosen = index == open.slide;
            names = names.child(
                div()
                    .id(("ws-slide", index))
                    .w_full()
                    .flex_shrink_0()
                    .min_h(px(40.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(R_SM))
                    .when(chosen, |d| d.bg(t.surface_2))
                    .hover(|s| s.bg(t.surface_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(18.0))
                            .flex_shrink_0()
                            .text_size(px(TEXT_META))
                            .text_color(t.text_2)
                            .child((index + 1).to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(TEXT_CONTROL))
                            .line_height(relative(1.35))
                            .text_color(t.text)
                            .child(title.unwrap_or_else(|| "Slide".into())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(open) = &mut this.state.organization.artifact {
                            open.slide = index;
                        }
                        cx.notify();
                    })),
            );
        }
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .child(
                div()
                    .w(px(176.0))
                    .h_full()
                    .min_h_0()
                    .flex_shrink_0()
                    .border_r_1()
                    .border_color(t.border)
                    .flex()
                    .flex_col()
                    .child(nv_scroll_y_stretch("workspace-slides", &self.slides_scroll, names)),
            )
            .child(
                div().flex_1().min_w_0().h_full().min_h_0().flex().flex_col().child(
                    nv_scroll_y_stretch(
                        "workspace-slide",
                        &self.organization_scroll,
                        div()
                            .w_full()
                            .p(px(24.0))
                            .child(self.organization_artifact(t, cx)),
                    ),
                ),
            )
    }

    fn folder_choices(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        actions()
            .child(
                button("ws-new-folder", "Make a folder", NvButtonVariant::Primary, None, t)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.set_project_folder(None);
                        cx.notify();
                    })),
            )
            .child(
                button("ws-pick-folder", "Choose a folder", NvButtonVariant::Secondary, None, t)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pick_folder(cx, |state, path| {
                            state.set_project_folder(Some(path));
                        });
                    })),
            )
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
                        .font_family(FONT_CODE)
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
                .font_family(FONT_CODE)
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

    fn workspace_files(&self, code: bool, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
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
            if !code && self.has_project_artifacts() {
                return nv_scroll_y_stretch(
                    "workspace-made",
                    &self.organization_scroll,
                    div()
                        .w_full()
                        .p(px(24.0))
                        .flex()
                        .flex_col()
                        .gap(px(20.0))
                        .child(self.file_list(self.state.organization.project_id.as_deref(), 60, t, cx))
                        .children((!has_folder).then(|| {
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(10.0))
                                .child(section("This project has no folder yet", t))
                                .child(self.folder_choices(t, cx))
                        })),
                )
                .into_any_element();
            }
            let (title, text) = match (has_folder, code) {
                (true, true) => ("No code yet", "Files show up here as your crew writes them."),
                (true, false) => ("Nothing here yet", "Files show up here as your crew makes them."),
                (false, _) => (
                    "This project has no folder yet",
                    "With one, your whole crew works on the same files. What they made before stays where it is.",
                ),
            };
            return nothing_yet(title, text, t)
                .children((!has_folder).then(|| self.folder_choices(t, cx)))
                .into_any_element();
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
                .font_family(FONT_CODE)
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

/// What the preview will hold, before there is anything in it.
fn coming(
    kind: Option<ProjectKind>,
    status: Option<ResultStatus>,
) -> (&'static str, &'static str) {
    let (title, before) = coming_first(kind);
    let text = match status {
        None => before,
        Some(ResultStatus::Working) => "Your crew is working on it. The chat shows how far they are.",
        Some(ResultStatus::Done) => "There is nothing to show yet. The chat says what was done.",
        Some(_) => "There is nothing to show yet. The chat has what you can do next.",
    };
    (title, text)
}

fn coming_first(kind: Option<ProjectKind>) -> (&'static str, &'static str) {
    match kind {
        Some(ProjectKind::Game) => (
            "Your game will run here",
            "Ask in the chat, then press Start. You can play it as soon as the first part works.",
        ),
        Some(ProjectKind::App | ProjectKind::Website | ProjectKind::Software) => (
            "You can try it here",
            "Ask in the chat, then press Start. Run shows up here as soon as something works.",
        ),
        Some(ProjectKind::Presentation) => (
            "Your slides will show here",
            "Ask in the chat, then press Start.",
        ),
        Some(ProjectKind::Video) => (
            "Your video will play here",
            "Ask in the chat, then press Start.",
        ),
        _ => (
            "Your result will show here",
            "Ask in the chat, then press Start.",
        ),
    }
}

fn nothing_yet(title: &'static str, text: &'static str, t: &NomiTokens) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .w_full()
        .p(px(24.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14.0))
        .child(nv_mascot(CrewId::Nomi, 60.0))
        .child(
            div()
                .text_size(px(20.0))
                .font_weight(FontWeight::BOLD)
                .text_color(t.text)
                .child(title),
        )
        .child(
            div()
                .w(px(360.0))
                .max_w_full()
                .text_center()
                .text_size(px(TEXT_BODY))
                .line_height(relative(1.5))
                .text_color(t.text_2)
                .child(text),
        )
}

/// Text that ends in dots when it does not fit. `truncate` cuts it off without them, because gpui
/// keeps the first size it measured for text that never wraps. Only for a column
/// outside a scroll area: elsewhere it shrinks to a few letters, so let the text wrap there.
fn one_line() -> Div {
    div().w_full().overflow_hidden().text_ellipsis().line_clamp(1)
}

/// One of the two sides of the page.
fn panel(t: &NomiTokens) -> Div {
    div()
        .h_full()
        .min_w_0()
        .min_h_0()
        .rounded(px(R_LG))
        .bg(t.bg)
        .border_1()
        .border_color(t.border)
        .overflow_hidden()
        .flex()
        .flex_col()
}

fn panel_header(t: &NomiTokens) -> Div {
    div()
        .h(px(60.0))
        .w_full()
        .flex_shrink_0()
        .px(px(14.0))
        .border_b_1()
        .border_color(t.border)
        .flex()
        .items_center()
        .gap(px(10.0))
}

fn step_chip(label: &'static str, tone: TaskStatus, t: &NomiTokens) -> Div {
    let (bg, ink) = match tone {
        TaskStatus::Succeeded => (t.accent_soft, t.accent_text),
        TaskStatus::InProgress => (t.warn_soft, t.warn),
        TaskStatus::Failed => (t.danger_soft, t.danger),
        TaskStatus::Pending | TaskStatus::Cancelled => (t.surface_2, t.text_2),
    };
    div()
        .flex_shrink_0()
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(R_PILL))
        .bg(bg)
        .text_size(px(TEXT_META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .whitespace_nowrap()
        .child(label)
}

/// Something a crew member says, with room for a card below it.
fn speech(name: &str, role: Option<String>, crew: CrewId, text: &str, t: &NomiTokens) -> Div {
    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(nv_mascot(crew, 24.0))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(TEXT_BODY))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(name.to_owned()),
                )
                .children(role.map(|role| {
                    div()
                        .flex_shrink_0()
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(R_XS))
                        .bg(t.surface_2)
                        .text_size(px(TEXT_META))
                        .text_color(t.text_2)
                        .whitespace_nowrap()
                        .child(role)
                })),
        )
        .child(
            div()
                .w_full()
                .text_size(px(TEXT_BODY))
                .line_height(relative(1.5))
                .text_color(t.text)
                .child(text.to_owned()),
        )
}
