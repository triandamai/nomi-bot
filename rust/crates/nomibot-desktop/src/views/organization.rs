use std::path::PathBuf;

use gpui::{
    div, img, prelude::*, px, relative, AnyElement, Context, Div, Entity, FontWeight, IntoElement,
    ObjectFit, SharedString, Stateful, Window,
};
use gpui_component::input::{Input, InputState};
use gpui_component::switch::Switch;
use gpui_component::IconName;
use nomibot_core::{
    ArtifactKind, DecisionKind, ExecutionAttemptStatus, PendingDecision, ProjectProgress,
    SlidePart, TaskStatus,
};

use crate::ds::blocks::{nv_mascot, nv_setting_row, nv_state_banner, NvStateKind};
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{
    nv_badge, nv_button, nv_card, nv_choice_chip, nv_dialog_overlay, NvBadgeTone, NvButtonSize,
    NvButtonVariant, NvCardElevation, NvCardPadding,
};
use crate::ds::shells::{nv_scroll_y, nv_top_bar};
use crate::ds::tokens::{FONT_CODE, CrewId, NomiTokens, R_MD, TEXT_CONTROL, TEXT_META, TEXT_TITLE};
use crate::home::HomeDecision;
use crate::organization::{
    ago, artifact_kind_label, capability_label, run_status_label, task_status_label, trigger_label,
    OrganizationDialog, OrganizationTab, RepeatEvery,
};
use crate::state::NavPage;
use crate::NomiBotApp;

const STUDIO_KINDS: [ArtifactKind; 7] = [
    ArtifactKind::Document,
    ArtifactKind::Presentation,
    ArtifactKind::Image,
    ArtifactKind::Video,
    ArtifactKind::Audio,
    ArtifactKind::SocialContent,
    ArtifactKind::Campaign,
];

pub fn button(
    id: impl Into<SharedString>,
    label: &'static str,
    variant: NvButtonVariant,
    icon: Option<IconName>,
    t: &NomiTokens,
) -> Stateful<Div> {
    nv_button(id, label, variant, NvButtonSize::Sm, icon, None, t)
}

pub fn section(label: impl Into<SharedString>, t: &NomiTokens) -> Div {
    div()
        .flex_shrink_0()
        .text_size(px(TEXT_META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_3)
        .child(label.into())
}

pub fn list_card(t: &NomiTokens) -> Div {
    nv_card(NvCardElevation::Flat, NvCardPadding::None, t)
        .w_full()
        .overflow_hidden()
}

fn text_card(text: impl Into<SharedString>, t: &NomiTokens) -> Div {
    nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
        .w_full()
        .text_size(px(TEXT_CONTROL))
        .line_height(relative(1.55))
        .text_color(t.text_2)
        .child(text.into())
}

pub fn actions() -> Div {
    div().flex().items_center().gap(px(8.0))
}

fn status_tone(status: TaskStatus) -> NvBadgeTone {
    match status {
        TaskStatus::Pending | TaskStatus::Cancelled => NvBadgeTone::Neutral,
        TaskStatus::InProgress => NvBadgeTone::Warn,
        TaskStatus::Succeeded => NvBadgeTone::Accent,
        TaskStatus::Failed => NvBadgeTone::Danger,
    }
}

pub fn status_badge(status: TaskStatus, t: &NomiTokens) -> Div {
    nv_badge(
        task_status_label(status),
        status_tone(status),
        status == TaskStatus::InProgress,
        t,
    )
}

fn progress_text(progress: &ProjectProgress) -> String {
    match progress.total_steps {
        0 => "No work yet".into(),
        total => format!("{} of {total} steps done", progress.finished_steps),
    }
}

impl NomiBotApp {
    pub fn render_organization(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let org = &self.state.organization;

        let mut tabs = nv_segmented_track(&t);
        for (tab, label) in [
            (OrganizationTab::Overview, "Overview"),
            (OrganizationTab::Work, "Work"),
            (OrganizationTab::Crew, "Crew"),
            (OrganizationTab::Studio, "Studio"),
            (OrganizationTab::Automations, "Automations"),
        ] {
            tabs = tabs.child(
                nv_segmented_option(
                    SharedString::from(format!("org-tab-{label}")),
                    label,
                    None,
                    org.tab == tab,
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.open_organization(tab);
                    cx.notify();
                })),
            );
        }
        let has_organization = org.selected_id.is_some();
        let discover = self.state.active_page == NavPage::Discover;
        let leading = if discover {
            div()
                .text_size(px(TEXT_CONTROL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child("Discover")
                .into_any_element()
        } else if has_organization {
            tabs.into_any_element()
        } else {
            div().into_any_element()
        };
        let trailing = if has_organization && !discover {
            button(
                "org-new-project",
                "New project",
                NvButtonVariant::Secondary,
                Some(IconName::Plus),
                &t,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_new_project(window, cx);
            }))
            .into_any_element()
        } else {
            div().into_any_element()
        };

        let content = if let Some(error) = org.error.clone() {
            nv_state_banner(
                NvStateKind::Error,
                "This page could not load",
                Some(error.into()),
                Some(
                    button(
                        "org-retry",
                        "Try again",
                        NvButtonVariant::Secondary,
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.refresh_organization();
                        cx.notify();
                    }))
                    .into_any_element(),
                ),
                &t,
            )
            .into_any_element()
        } else if discover && org.crew_preview.is_some() {
            self.organization_crew_preview(&t, cx)
        } else if discover {
            self.organization_discover(&t, cx)
        } else if !has_organization {
            self.organization_welcome(&t, cx)
        } else if org.overview.is_none() {
            nv_state_banner(NvStateKind::Loading, "Loading", None, None, &t).into_any_element()
        } else if org.artifact.is_some() {
            self.organization_artifact(&t, cx)
        } else {
            match org.tab {
                OrganizationTab::Overview => self.organization_overview(&t, cx),
                OrganizationTab::Work if org.plan.is_some() => self.organization_plan(&t, cx),
                OrganizationTab::Work => self.organization_work(&t, cx),
                OrganizationTab::Crew => self.organization_crew(&t, cx),
                OrganizationTab::Studio => self.organization_studio(&t, cx),
                OrganizationTab::Automations => self.organization_automations(&t, cx),
            }
        };

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(nv_top_bar(leading, trailing, true, &t))
            .child(nv_scroll_y(
                "org-scroll",
                &self.organization_scroll,
                div()
                    .w_full()
                    .max_w(px(860.0))
                    .px(px(32.0))
                    .py(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(content),
            ))
    }

    fn page() -> Div {
        div().w_full().flex().flex_col().gap(px(16.0))
    }

    fn organization_welcome(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        nv_state_banner(
            NvStateKind::Empty,
            "Give your crew something to run",
            Some("Create an organization for your own projects, or add an example you can look around in and remove at any time.".into()),
            Some(
                actions()
                    .child(
                        button("org-create", "Create organization", NvButtonVariant::Primary, Some(IconName::Plus), t)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_organization_dialog(
                                    OrganizationDialog::NewOrganization,
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .child(self.example_button(t, cx))
                    .into_any_element(),
            ),
            t,
        )
        .into_any_element()
    }

    fn example_button(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Stateful<Div> {
        button(
            "org-example",
            "Add example",
            NvButtonVariant::Secondary,
            None,
            t,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.add_example_organization();
            cx.notify();
        }))
    }

    fn organization_overview(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let org = &self.state.organization;
        let Some(overview) = &org.overview else {
            return div().into_any_element();
        };
        let mut page = Self::page();

        if org.organizations.len() > 1 {
            let mut chips = div().flex().flex_wrap().gap(px(8.0));
            for organization in &org.organizations {
                let id = organization.id.clone();
                chips = chips.child(
                    nv_choice_chip(
                        SharedString::from(format!("org-pick-{id}")),
                        organization.name.clone(),
                        None,
                        org.selected_id.as_ref() == Some(&id),
                        t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.select_organization(&id);
                        cx.notify();
                    })),
                );
            }
            page = page.child(chips);
        } else if let Some(organization) = self.state.selected_organization() {
            page = page.child(
                div()
                    .text_size(px(TEXT_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(organization.name.clone()),
            );
        }

        if !overview.decisions.is_empty() {
            let mut card = list_card(t);
            let last = overview.decisions.len() - 1;
            for (index, decision) in overview.decisions.iter().enumerate() {
                card = card.child(self.decision_row(
                    &self.with_project(decision),
                    index,
                    index == last,
                    t,
                    cx,
                ));
            }
            page = page.child(section("Waiting for you", t)).child(card);
        }

        page = page.child(section("Projects", t));
        if overview.projects.is_empty() {
            page = page.child(self.no_project(t, cx));
        } else {
            let mut card = list_card(t);
            let last = overview.projects.len() - 1;
            for (index, progress) in overview.projects.iter().enumerate() {
                let id = progress.project.id.clone();
                let badge = if progress.failed_steps > 0 {
                    Some(status_badge(TaskStatus::Failed, t))
                } else if progress.running_steps > 0 {
                    Some(status_badge(TaskStatus::InProgress, t))
                } else {
                    None
                };
                card = card.child(nv_setting_row(
                    progress.project.name.clone(),
                    Some(progress_text(progress).into()),
                    actions()
                        .children(badge)
                        .child(
                            button(
                                SharedString::from(format!("org-open-{id}")),
                                "Open",
                                NvButtonVariant::Secondary,
                                None,
                                t,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.open_project(&id, window, cx);
                                },
                            )),
                        )
                        .into_any_element(),
                    index == last,
                    t,
                ));
            }
            page = page.child(card);
        }

        if !overview.artifacts.is_empty() {
            page = page
                .child(section("Recent files", t))
                .child(self.file_list(None, 5, t, cx));
        }

        if !overview.activity.is_empty() {
            let mut card = list_card(t);
            let shown = overview.activity.len().min(8);
            for (index, item) in overview.activity.iter().take(shown).enumerate() {
                card = card.child(nv_setting_row(
                    item.text.clone(),
                    Some(self.state.project_name(&item.project_id).into()),
                    self.age(item.at_ms, t),
                    index + 1 == shown,
                    t,
                ));
            }
            page = page.child(section("Recent activity", t)).child(card);
        }

        page.child(
            actions()
                .child(
                    button(
                        "org-create",
                        "New organization",
                        NvButtonVariant::Ghost,
                        Some(IconName::Plus),
                        t,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_organization_dialog(
                            OrganizationDialog::NewOrganization,
                            window,
                            cx,
                        );
                    })),
                )
                .child(self.example_button(t, cx))
                .child(
                    button(
                        "org-remove",
                        "Remove organization",
                        NvButtonVariant::Ghost,
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_organization_dialog(
                            OrganizationDialog::RemoveOrganization,
                            window,
                            cx,
                        );
                    })),
                ),
        )
        .into_any_element()
    }

    fn age(&self, at_ms: u64, t: &NomiTokens) -> AnyElement {
        div()
            .text_size(px(TEXT_META))
            .text_color(t.text_3)
            .child(ago(at_ms))
            .into_any_element()
    }

    /// A decision in the organization on screen.
    pub fn with_project(&self, decision: &PendingDecision) -> HomeDecision {
        HomeDecision {
            organization_id: self
                .state
                .organization
                .selected_id
                .clone()
                .unwrap_or_default(),
            project: self.state.project_name(&decision.project_id),
            decision: decision.clone(),
        }
    }

    pub fn decision_row(
        &self,
        item: &HomeDecision,
        index: usize,
        last: bool,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let (decision, project) = (&item.decision, &item.project);
        let what = match &decision.kind {
            DecisionKind::Artifact { version, .. } => format!("Review version {version}"),
            DecisionKind::AutomationRun { .. } => "Automation wants to run".into(),
            DecisionKind::Tool { tool_name, .. } => format!("Wants to use {tool_name}"),
        };
        let mut row = actions();
        if let DecisionKind::Artifact { artifact_id, .. } = &decision.kind {
            let (organization_id, artifact_id) =
                (item.organization_id.clone(), artifact_id.clone());
            row = row.child(
                button(
                    SharedString::from(format!("org-look-{index}")),
                    "View",
                    NvButtonVariant::Ghost,
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.show_file(&organization_id, &artifact_id);
                    cx.notify();
                })),
            );
        }
        for (approve, label, variant) in [
            (false, "Decline", NvButtonVariant::Secondary),
            (true, "Approve", NvButtonVariant::Primary),
        ] {
            let decision = decision.clone();
            row = row.child(
                button(
                    SharedString::from(format!("org-decide-{label}-{index}")),
                    label,
                    variant,
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.decide(&decision, approve);
                    cx.notify();
                })),
            );
        }
        nv_setting_row(
            decision.title.clone(),
            Some(format!("{what} · {project}").into()),
            row.into_any_element(),
            last,
            t,
        )
    }

    fn no_project(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        nv_state_banner(
            NvStateKind::Empty,
            "No projects yet",
            Some("A project holds the work, the files, and the crew for one goal.".into()),
            Some(
                button(
                    "org-first-project",
                    "Create project",
                    NvButtonVariant::Primary,
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_new_project(window, cx);
                }))
                .into_any_element(),
            ),
            t,
        )
        .into_any_element()
    }

    /// Chips to switch project, or the way to make the first one.
    fn project_chips(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let org = &self.state.organization;
        let projects = org.overview.as_ref().map_or(&[][..], |o| &o.projects);
        if projects.is_empty() {
            return self.no_project(t, cx);
        }
        let mut chips = div().flex().flex_wrap().gap(px(8.0));
        for progress in projects {
            let id = progress.project.id.clone();
            chips = chips.child(
                nv_choice_chip(
                    SharedString::from(format!("org-project-{id}")),
                    progress.project.name.clone(),
                    None,
                    org.project_id.as_ref() == Some(&id),
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.select_project(&id);
                    cx.notify();
                })),
            );
        }
        chips.into_any_element()
    }

    fn input_row(&self, input: &Entity<InputState>, action: Stateful<Div>) -> Div {
        div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(div().flex_1().min_w_0().child(Input::new(input)))
            .child(action)
    }

    pub fn file_list(
        &self,
        project_id: Option<&str>,
        limit: usize,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let files: Vec<_> = self
            .state
            .organization
            .overview
            .iter()
            .flat_map(|o| &o.artifacts)
            .filter(|a| project_id.is_none_or(|id| a.project_id == id))
            .take(limit)
            .collect();
        let count = files.len();
        let mut card = list_card(t);
        for (index, artifact) in files.into_iter().enumerate() {
            let id = artifact.id.clone();
            card = card.child(nv_setting_row(
                artifact.title.clone(),
                Some(
                    format!(
                        "{} · Version {} · {}",
                        artifact_kind_label(artifact.kind),
                        artifact.current_version,
                        ago(artifact.updated_at_ms)
                    )
                    .into(),
                ),
                button(
                    SharedString::from(format!("org-file-{id}")),
                    "View",
                    NvButtonVariant::Secondary,
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.open_artifact(&id);
                    cx.notify();
                }))
                .into_any_element(),
                index + 1 == count,
                t,
            ));
        }
        card.into_any_element()
    }

    fn organization_work(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let mut page = Self::page().child(self.project_chips(t, cx));
        let Some(progress) = self.state.selected_project() else {
            return page.into_any_element();
        };
        page = page.child(
            self.input_row(
                &self.org_work_input,
                nv_button(
                    "org-assign",
                    "Assign",
                    NvButtonVariant::Primary,
                    NvButtonSize::Md,
                    None,
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.submit_organization_work(window, cx);
                })),
            ),
        );

        page = page.child(section("Plans", t));
        if progress.plans.is_empty() {
            page = page.child(nv_state_banner(
                NvStateKind::Empty,
                "Nothing assigned yet",
                Some("Say what you need in your own words. Mention someone with @ to choose who does it.".into()),
                None,
                t,
            ));
        } else {
            let mut card = list_card(t);
            let last = progress.plans.len() - 1;
            for (index, plan) in progress.plans.iter().enumerate() {
                let id = plan.id.clone();
                card = card.child(nv_setting_row(
                    plan.title.clone(),
                    Some(ago(plan.updated_at_ms).into()),
                    actions()
                        .child(status_badge(plan.status, t))
                        .child(
                            button(
                                SharedString::from(format!("org-plan-{id}")),
                                "Open",
                                NvButtonVariant::Secondary,
                                None,
                                t,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.state.open_plan(&id);
                                    cx.notify();
                                },
                            )),
                        )
                        .into_any_element(),
                    index == last,
                    t,
                ));
            }
            page = page.child(card);
        }

        let project_id = progress.project.id.clone();
        let has_files = self
            .state
            .organization
            .overview
            .iter()
            .flat_map(|o| &o.artifacts)
            .any(|a| a.project_id == project_id);
        if has_files {
            page =
                page.child(section("Files", t))
                    .child(self.file_list(Some(&project_id), 30, t, cx));
        }
        page.into_any_element()
    }

    fn detail_header(
        &self,
        title: String,
        back: Stateful<Div>,
        trailing: Div,
        t: &NomiTokens,
    ) -> Div {
        div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(back)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(TEXT_TITLE))
                    .line_height(relative(1.3))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(title),
            )
            .child(trailing.flex_shrink_0())
    }

    fn organization_plan(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let Some(detail) = &self.state.organization.plan else {
            return div().into_any_element();
        };
        let back = button(
            "org-plan-back",
            "",
            NvButtonVariant::Ghost,
            Some(IconName::ArrowLeft),
            t,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.organization.plan = None;
            cx.notify();
        }));
        let mut trailing = actions().child(status_badge(detail.plan.status, t));
        if detail.plan.status == TaskStatus::Pending {
            trailing = trailing.child(
                button("org-plan-start", "Start", NvButtonVariant::Primary, None, t).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.state.start_open_plan();
                        cx.notify();
                    }),
                ),
            );
        } else {
            for (label, every) in [
                ("Repeat daily", RepeatEvery::Day),
                ("Repeat weekly", RepeatEvery::Week),
            ] {
                trailing = trailing.child(
                    button(label, label, NvButtonVariant::Secondary, None, t).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.state.repeat_open_plan(every);
                            cx.notify();
                        }),
                    ),
                );
            }
        }
        let mut page =
            Self::page().child(self.detail_header(detail.plan.title.clone(), back, trailing, t));
        if !detail.plan.description.is_empty() && detail.plan.description != detail.plan.title {
            page = page.child(text_card(detail.plan.description.clone(), t));
        }
        let crew = self
            .state
            .organization
            .overview
            .as_ref()
            .map_or(&[][..], |o| &o.crew);
        for step in &detail.steps {
            let owner = step
                .task
                .assignee
                .as_ref()
                .and_then(|a| crew.iter().find(|c| c.agent_id == a.participant_id));
            let waits_for: Vec<&str> = detail
                .steps
                .iter()
                .filter(|other| {
                    step.depends_on.contains(&other.task.id)
                        && other.task.status != TaskStatus::Succeeded
                })
                .map(|other| other.task.title.as_str())
                .collect();
            let mut facts: Vec<String> = owner.map(|o| o.name.clone()).into_iter().collect();
            if step.task.status == TaskStatus::Pending && !waits_for.is_empty() {
                facts.push(format!("Waits for {}", waits_for.join(", ")));
            }
            if step.attempts.len() > 1 {
                facts.push(format!("Tried {} times", step.attempts.len()));
            }
            if step.attempts.last().map(|a| a.status)
                == Some(ExecutionAttemptStatus::AwaitingApproval)
            {
                facts.push("Waiting for your approval".into());
            }
            let mut card = list_card(t).child(nv_setting_row(
                step.task.title.clone(),
                (!facts.is_empty()).then(|| facts.join(" · ").into()),
                actions()
                    .when_some(owner, |d, o| {
                        d.child(nv_mascot(CrewId::from_agent(&o.agent_id, &o.name), 18.0))
                    })
                    .child(status_badge(step.task.status, t))
                    .into_any_element(),
                step.result.is_none() && step.problem.is_none(),
                t,
            ));
            if let Some(problem) = &step.problem {
                card = card.child(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .text_size(px(TEXT_CONTROL))
                        .text_color(t.danger)
                        .child(problem.clone()),
                );
            }
            if let Some(result) = &step.result {
                card = card.child(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(10.0))
                        .text_size(px(TEXT_CONTROL))
                        .line_height(relative(1.55))
                        .text_color(t.text_2)
                        .child(div().w_full().line_clamp(12).child(result.clone()))
                        .children(
                            step.deliverable
                                .as_ref()
                                .and_then(|d| d.artifact_id.clone())
                                .map(|id| {
                                    button(
                                        SharedString::from(format!(
                                            "org-step-file-{}",
                                            step.task.id
                                        )),
                                        "View file",
                                        NvButtonVariant::Secondary,
                                        Some(IconName::File),
                                        t,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.state.open_artifact(&id);
                                            cx.notify();
                                        },
                                    ))
                                }),
                        ),
                );
            }
            page = page.child(card);
        }
        page.into_any_element()
    }

    pub fn organization_artifact(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let Some(open) = &self.state.organization.artifact else {
            return div().into_any_element();
        };
        let artifact_id = open.artifact.id.clone();
        let back = button(
            "org-file-back",
            "",
            NvButtonVariant::Ghost,
            Some(IconName::ArrowLeft),
            t,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.organization.artifact = None;
            cx.notify();
        }));
        let in_chat = self.state.active_page == NavPage::Project;
        // On the project page nothing is asked: saving a file is agreeing to it.
        let decision = self
            .state
            .organization
            .overview
            .iter()
            .filter(|_| !in_chat)
            .flat_map(|o| &o.decisions)
            .find(|d| {
                matches!(&d.kind, DecisionKind::Artifact { artifact_id, .. }
                    if artifact_id == &open.artifact.id)
            });
        let mut trailing = actions();
        if !in_chat || self.state.workspace.changing.is_none() {
            trailing = trailing.child(
                button(
                    "org-file-change",
                    "Request changes",
                    NvButtonVariant::Secondary,
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    if in_chat {
                        this.start_changes(&artifact_id, window, cx);
                        return;
                    }
                    this.open_organization_dialog(
                        OrganizationDialog::RequestChanges {
                            artifact_id: artifact_id.clone(),
                        },
                        window,
                        cx,
                    );
                })),
            );
        }
        let trailing = trailing.child(
                button(
                    "org-file-save",
                    "Save a copy",
                    NvButtonVariant::Secondary,
                    None,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let saved = if in_chat {
                        this.state.save_open_artifact()
                    } else {
                        this.state.export_open_artifact()
                    };
                    if let Some((name, content)) = saved {
                        this.save_file(name, content, cx);
                    }
                    cx.notify();
                })),
            );
        let mut page =
            Self::page().child(self.detail_header(open.artifact.title.clone(), back, trailing, t));

        if let Some(decision) = decision {
            page = page.child(list_card(t).debug_selector(|| "file-decision".into()).child(self.decision_row(
                &self.with_project(decision),
                0,
                true,
                t,
                cx,
            )));
        }

        page = page.child(section(artifact_kind_label(open.artifact.kind), t));
        let preview = if let Some(slide) = open.slides.get(open.slide) {
            Self::slide_view(slide, open.slide, open.slides.len(), t, cx)
        } else if open.is_playable() {
            let video = open.artifact.kind == ArtifactKind::Video;
            let here = crate::web_view::CAN_SHOW && self.state.active_page == NavPage::Project;
            nv_state_banner(
                NvStateKind::Empty,
                if video { "Your video is ready" } else { "Your recording is ready" },
                Some(
                    if here {
                        "Play it here to check it."
                    } else {
                        "It opens in the player on this computer."
                    }
                    .into(),
                ),
                Some(
                    button("org-file-play", "Play", NvButtonVariant::Primary, None, t)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if here {
                                this.state.show_media();
                            } else if let Some(path) = this.state.playable_file() {
                                cx.open_with_system(&path);
                            }
                            cx.notify();
                        }))
                        .into_any_element(),
                ),
                t,
            )
            .into_any_element()
        } else if let Some(image) = &open.image {
            nv_card(NvCardElevation::Flat, NvCardPadding::Sm, t)
                .w_full()
                .child(
                    img(image.clone())
                        .w_full()
                        .max_h(px(520.0))
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element()
        } else if let Some(excerpt) = &open.preview.excerpt {
            text_card(excerpt.clone(), t).into_any_element()
        } else {
            nv_state_banner(
                NvStateKind::Empty,
                "No preview for this file",
                Some("Save a copy to open it in another app.".into()),
                None,
                t,
            )
            .into_any_element()
        };
        page = page.child(preview);
        if open.preview.truncated && open.slides.is_empty() {
            page = page.child(section(
                "This is the beginning. Save a copy to read all of it.",
                t,
            ));
        }
        page.into_any_element()
    }

    fn slide_view(
        parts: &[SlidePart],
        index: usize,
        count: usize,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut slide = nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
            .w_full()
            .min_h(px(360.0))
            .p(px(40.0))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(14.0));
        for part in parts {
            let words = |text: &str, size: f32| {
                div()
                    .w_full()
                    .text_size(px(size))
                    .line_height(relative(1.4))
                    .text_color(t.text)
                    .child(text.to_owned())
            };
            slide = slide.child(match part {
                SlidePart::Heading(level, text) => {
                    words(text, if *level == 1 { 32.0 } else { 24.0 })
                        .font_weight(FontWeight::SEMIBOLD)
                }
                SlidePart::Text(text) => words(text, 18.0),
                SlidePart::Item(mark, text) => div()
                    .w_full()
                    .flex()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(18.0))
                            .line_height(relative(1.4))
                            .text_color(t.text_2)
                            .child(mark.clone()),
                    )
                    .child(words(text, 18.0).flex_1().min_w_0()),
                SlidePart::Quote(text) => words(text, 18.0)
                    .pl(px(14.0))
                    .border_l_2()
                    .border_color(t.border)
                    .text_color(t.text_2),
                SlidePart::Code(text) => words(text, 14.0)
                    .p(px(12.0))
                    .rounded(px(R_MD))
                    .bg(t.surface_2)
                    .font_family(FONT_CODE),
            });
        }
        let turn = |id: &'static str, label: &'static str, by: isize, cx: &mut Context<Self>| {
            button(id, label, NvButtonVariant::Secondary, None, t).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.state.turn_slide(by);
                    cx.notify();
                },
            ))
        };
        let mut controls = actions().w_full().justify_center();
        if index > 0 {
            controls = controls.child(turn("slide-back", "Back", -1, cx));
        }
        controls = controls.child(section(format!("Slide {} of {count}", index + 1), t));
        if index + 1 < count {
            controls = controls.child(turn("slide-next", "Next", 1, cx));
        }
        div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(slide)
            .child(controls)
            .into_any_element()
    }

    fn organization_crew(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let overview = self.state.organization.overview.as_ref();
        let crew = overview.map_or(&[][..], |o| &o.crew);
        if crew.is_empty() {
            return nv_state_banner(
                NvStateKind::Empty,
                "No crew here yet",
                Some("Add the Studio crew to a project, or install a crew someone shared.".into()),
                Some(
                    button(
                        "org-crew-studio",
                        "Open Studio",
                        NvButtonVariant::Primary,
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.open_organization(OrganizationTab::Studio);
                        cx.notify();
                    }))
                    .into_any_element(),
                ),
                t,
            )
            .into_any_element();
        }
        let mut card = list_card(t);
        let last = crew.len() - 1;
        for (index, member) in crew.iter().enumerate() {
            let projects: Vec<String> = member
                .project_ids
                .iter()
                .map(|id| self.state.project_name(id))
                .collect();
            let doing = match &member.current_task {
                Some(task) => format!("Working on {task}"),
                None => projects.join(", "),
            };
            card = card.child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .pl(px(16.0))
                    .when(index != last, |d| d.border_b_1().border_color(t.border))
                    .child(nv_mascot(
                        CrewId::from_agent(&member.agent_id, &member.name),
                        26.0,
                    ))
                    .child(nv_setting_row(
                        member.name.clone(),
                        Some(doing.into()),
                        if member.current_task.is_some() {
                            status_badge(TaskStatus::InProgress, t).into_any_element()
                        } else {
                            nv_badge("Free", NvBadgeTone::Neutral, false, t).into_any_element()
                        },
                        true,
                        t,
                    )),
            );
        }
        card.into_any_element()
    }

    fn organization_studio(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let mut page = Self::page().child(self.project_chips(t, cx));
        if self.state.selected_project().is_none() {
            return page.into_any_element();
        }
        if !self.state.organization.has_studio_crew {
            return page
                .child(nv_state_banner(
                    NvStateKind::Empty,
                    "Bring in the Studio crew",
                    Some("Eight specialists who plan, write, design, and review documents, presentations, images, and video together.".into()),
                    Some(
                        button("org-studio-add", "Add Studio crew", NvButtonVariant::Primary, None, t)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.install_studio_crew();
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                    t,
                ))
                .into_any_element();
        }

        let picked = self
            .state
            .organization
            .studio_kind
            .unwrap_or(ArtifactKind::Document);
        let mut kinds = div().flex().flex_wrap().gap(px(8.0));
        for kind in STUDIO_KINDS {
            kinds = kinds.child(
                nv_choice_chip(
                    SharedString::from(format!("org-kind-{}", artifact_kind_label(kind))),
                    artifact_kind_label(kind),
                    None,
                    kind == picked,
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.organization.studio_kind = Some(kind);
                    cx.notify();
                })),
            );
        }
        page = page
            .child(section("What should they make?", t))
            .child(kinds)
            .child(
                self.input_row(
                    &self.org_brief_input,
                    nv_button(
                        "org-produce",
                        "Start",
                        NvButtonVariant::Primary,
                        NvButtonSize::Md,
                        None,
                        None,
                        t,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.submit_organization_brief(window, cx);
                    })),
                ),
            );

        if let Some(studio) = &self.state.organization.studio {
            let mut card = list_card(t);
            let last = studio.capabilities.len().saturating_sub(1);
            for (index, capability) in studio.capabilities.iter().enumerate() {
                let ready = capability.unavailable_reason.is_none();
                card = card.child(nv_setting_row(
                    capability_label(capability.capability),
                    capability.unavailable_reason.clone().map(Into::into),
                    nv_badge(
                        if ready { "Ready" } else { "Not set up" },
                        if ready {
                            NvBadgeTone::Accent
                        } else {
                            NvBadgeTone::Neutral
                        },
                        false,
                        t,
                    )
                    .into_any_element(),
                    index == last,
                    t,
                ));
            }
            page = page.child(section("What Studio can use", t)).child(card);
        }
        page.into_any_element()
    }

    fn organization_automations(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let mut page = Self::page().child(self.project_chips(t, cx));
        if self.state.selected_project().is_none() {
            return page.into_any_element();
        }
        let Some(snapshot) = &self.state.organization.automations else {
            return page.into_any_element();
        };
        if snapshot.automations.is_empty() {
            return page
                .child(nv_state_banner(
                    NvStateKind::Empty,
                    "Nothing repeats yet",
                    Some(
                        "Open a plan that has started and choose Repeat daily or Repeat weekly."
                            .into(),
                    ),
                    None,
                    t,
                ))
                .into_any_element();
        }
        let mut card = list_card(t);
        let last = snapshot.automations.len() - 1;
        for (index, automation) in snapshot.automations.iter().enumerate() {
            let hint = if automation.require_approval {
                format!("{} · Asks you first", trigger_label(automation.trigger))
            } else {
                trigger_label(automation.trigger)
            };
            let (run_id, delete_id) = (automation.id.clone(), automation.id.clone());
            let switched = automation.clone();
            card = card.child(nv_setting_row(
                automation.name.clone(),
                Some(hint.into()),
                actions()
                    .child(
                        button(
                            SharedString::from(format!("org-auto-run-{run_id}")),
                            "Run now",
                            NvButtonVariant::Secondary,
                            None,
                            t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.run_automation(&run_id);
                            cx.notify();
                        })),
                    )
                    .child(
                        button(
                            SharedString::from(format!("org-auto-del-{delete_id}")),
                            "Delete",
                            NvButtonVariant::Ghost,
                            None,
                            t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.delete_automation(&delete_id);
                            cx.notify();
                        })),
                    )
                    .child(
                        Switch::new(SharedString::from(format!("org-auto-on-{}", automation.id)))
                            .checked(automation.enabled)
                            .on_click(cx.listener(move |this, checked, _, cx| {
                                this.state.set_automation_enabled(&switched, *checked);
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
                index == last,
                t,
            ));
        }
        page = page.child(card);

        if !snapshot.runs.is_empty() {
            let mut card = list_card(t);
            let shown = snapshot.runs.len().min(15);
            for (index, run) in snapshot.runs.iter().take(shown).enumerate() {
                let name = snapshot
                    .automations
                    .iter()
                    .find(|a| a.id == run.automation_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_default();
                card = card.child(nv_setting_row(
                    name,
                    Some(
                        run.note
                            .clone()
                            .unwrap_or_else(|| ago(run.created_at_ms))
                            .into(),
                    ),
                    nv_badge(run_status_label(run.status), NvBadgeTone::Neutral, false, t)
                        .into_any_element(),
                    index + 1 == shown,
                    t,
                ));
            }
            page = page.child(section("Recent runs", t)).child(card);
        }
        page.into_any_element()
    }

    fn organization_discover(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let org = &self.state.organization;
        let mut page = Self::page().child(
            self.input_row(
                &self.org_search_input,
                nv_button(
                    "org-import",
                    "Open crew file",
                    NvButtonVariant::Primary,
                    NvButtonSize::Md,
                    None,
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.pick_crew_file(cx))),
            )
            .child(
                nv_button(
                    "org-share",
                    "Share a crew",
                    NvButtonVariant::Secondary,
                    NvButtonSize::Md,
                    None,
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_organization_dialog(OrganizationDialog::ShareCrew, window, cx);
                })),
            ),
        );
        if org.catalog.is_empty() {
            let (title, detail) = if org.catalog_search.trim().is_empty() {
                (
                    "No crews saved yet",
                    "Open a crew file someone sent you, or share your own. You always see what is inside before it joins.",
                )
            } else {
                ("No crews match", "Try another word.")
            };
            return page
                .child(nv_state_banner(
                    NvStateKind::Empty,
                    title,
                    Some(detail.into()),
                    None,
                    t,
                ))
                .into_any_element();
        }
        let mut card = list_card(t);
        let last = org.catalog.len() - 1;
        for (index, entry) in org.catalog.iter().enumerate() {
            let digest = entry.digest.clone();
            let mut facts = vec![format!("Version {}", entry.version)];
            if entry.based_on.is_some() {
                facts.push("Remix".into());
            }
            if !entry.installed_project_ids.is_empty() {
                facts.push("Installed".into());
            }
            card = card.child(nv_setting_row(
                entry.name.clone(),
                Some(facts.join(" · ").into()),
                actions()
                    .when(entry.is_mine, |d| {
                        d.child(nv_badge("Yours", NvBadgeTone::Accent, false, t))
                    })
                    .child(
                        button(
                            SharedString::from(format!("org-crew-{digest}")),
                            "Look inside",
                            NvButtonVariant::Secondary,
                            None,
                            t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.preview_catalog_crew(&digest);
                            cx.notify();
                        })),
                    )
                    .into_any_element(),
                index == last,
                t,
            ));
        }
        page = page.child(card);
        page.into_any_element()
    }

    fn organization_crew_preview(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let Some(shown) = &self.state.organization.crew_preview else {
            return div().into_any_element();
        };
        let preview = &shown.preview;
        let package = &preview.package;
        let back = button(
            "org-crew-back",
            "",
            NvButtonVariant::Ghost,
            Some(IconName::ArrowLeft),
            t,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.organization.crew_preview = None;
            cx.notify();
        }));
        let mut trailing = actions();
        if self.state.selected_project().is_some() {
            trailing = trailing.child(
                button(
                    "org-crew-install",
                    "Add to project",
                    NvButtonVariant::Primary,
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.install_previewed_crew();
                    cx.notify();
                })),
            );
        }
        let mut page = Self::page()
            .child(self.detail_header(package.name.clone(), back, trailing, t))
            .child(self.project_picker_for_crew(t, cx));
        if preview.name_used_by_another_publisher {
            page = page.child(nv_state_banner(
                NvStateKind::Offline,
                "Another publisher already uses this name",
                Some("Check with the sender that this is the crew you expect.".into()),
                None,
                t,
            ));
        }
        let publisher: String = package.publisher.chars().take(16).collect();
        let mut facts = list_card(t)
            .child(nv_setting_row(
                "Publisher",
                Some("Compare this with the sender to be sure who made it.".into()),
                nv_badge(
                    if preview.is_mine {
                        "You".to_owned()
                    } else {
                        publisher
                    },
                    NvBadgeTone::Neutral,
                    false,
                    t,
                )
                .into_any_element(),
                false,
                t,
            ))
            .child(nv_setting_row(
                "Version",
                None,
                nv_badge(package.version.clone(), NvBadgeTone::Neutral, false, t)
                    .into_any_element(),
                package.based_on.is_none(),
                t,
            ));
        if let Some(source) = &package.based_on {
            facts = facts.child(nv_setting_row(
                "Remixed from",
                None,
                nv_badge(
                    format!("{} {}", source.slug, source.version),
                    NvBadgeTone::Neutral,
                    false,
                    t,
                )
                .into_any_element(),
                true,
                t,
            ));
        }
        page = page.child(facts);
        if !package.description.is_empty() {
            page = page.child(text_card(package.description.clone(), t));
        }
        page = page.child(section(
            "Instructions each member follows. They join without tools, accounts, or memory.",
            t,
        ));
        for agent in &package.agents {
            page = page.child(
                nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        actions()
                            .child(nv_mascot(
                                CrewId::from_agent(&agent.role, &agent.name),
                                20.0,
                            ))
                            .child(
                                div()
                                    .text_size(px(TEXT_CONTROL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(agent.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_CONTROL))
                            .line_height(relative(1.55))
                            .text_color(t.text_2)
                            .child(agent.instructions.clone()),
                    ),
            );
        }
        if !package.plans.is_empty() {
            page = page.child(section("Plans, waiting for you to start them", t));
            for plan in &package.plans {
                let mut card = list_card(t).child(nv_setting_row(
                    plan.title.clone(),
                    (!plan.description.is_empty()).then(|| plan.description.clone().into()),
                    div().into_any_element(),
                    plan.steps.is_empty(),
                    t,
                ));
                let last = plan.steps.len().saturating_sub(1);
                for (index, step) in plan.steps.iter().enumerate() {
                    card = card.child(nv_setting_row(
                        step.title.clone(),
                        (!step.description.is_empty()).then(|| step.description.clone().into()),
                        div().into_any_element(),
                        index == last,
                        t,
                    ));
                }
                page = page.child(card);
            }
        }
        page.into_any_element()
    }

    /// Switching project normally closes what is open, so this only changes the target.
    fn project_picker_for_crew(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        if self.state.organization.selected_id.is_none() {
            return self.organization_welcome(t, cx);
        }
        let org = &self.state.organization;
        let projects = org.overview.as_ref().map_or(&[][..], |o| &o.projects);
        if projects.is_empty() {
            return self.no_project(t, cx);
        }
        let mut chips = div().flex().flex_wrap().gap(px(8.0));
        for progress in projects {
            let id = progress.project.id.clone();
            chips = chips.child(
                nv_choice_chip(
                    SharedString::from(format!("org-target-{id}")),
                    progress.project.name.clone(),
                    None,
                    org.project_id.as_ref() == Some(&id),
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.organization.project_id = Some(id.clone());
                    cx.notify();
                })),
            );
        }
        chips.into_any_element()
    }

    pub fn submit_organization_work(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.org_work_input.read(cx).value().to_string();
        if self.state.assign_work(&text) {
            self.org_work_input
                .update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    pub fn submit_organization_brief(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.org_brief_input.read(cx).value().to_string();
        let kind = self
            .state
            .organization
            .studio_kind
            .unwrap_or(ArtifactKind::Document);
        if self.state.start_production(kind, &text) {
            self.org_brief_input
                .update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    pub fn open_organization_dialog(
        &mut self,
        dialog: OrganizationDialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placeholder = match dialog {
            OrganizationDialog::NewOrganization => "e.g. Acme Studio",
            OrganizationDialog::RequestChanges { .. } => "What should be different?",
            OrganizationDialog::ShareCrew => "e.g. Launch Crew",
            OrganizationDialog::RemoveOrganization => "",
        };
        self.state.organization.dialog = Some(dialog);
        self.org_dialog_input.update(cx, |s, cx| {
            s.set_placeholder(placeholder, window, cx);
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    pub fn submit_organization_dialog(&mut self, cx: &mut Context<Self>) {
        let text = self.org_dialog_input.read(cx).value().to_string();
        if self.state.organization.dialog == Some(OrganizationDialog::ShareCrew) {
            if let Some((name, content)) = self.state.share_crew(&text) {
                self.state.organization.dialog = None;
                self.save_file(name, content.into_bytes(), cx);
            }
        } else {
            self.state.submit_organization_dialog(&text);
        }
        cx.notify();
    }

    pub fn render_organization_dialog(
        &self,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.state.organization.dialog.as_ref()?;
        let (title, detail, submit): (&str, &str, &'static str) = match dialog {
            OrganizationDialog::NewOrganization => {
                ("New organization", "A home for your projects and crew.", "Create")
            }
            OrganizationDialog::RequestChanges { .. } => (
                "Request changes",
                "The crew makes a new version. The current one stays.",
                "Send",
            ),
            OrganizationDialog::ShareCrew => (
                "Share a crew",
                "Saves a signed file with the selected project's crew and their instructions. Accounts, tools, memory, and plans stay private.",
                "Save file",
            ),
            OrganizationDialog::RemoveOrganization => (
                "Remove organization?",
                "This deletes its projects, plans, and files, plus example, Studio, and shared crew that nothing else uses. You can't undo this.",
                "Remove",
            ),
        };
        let removing = *dialog == OrganizationDialog::RemoveOrganization;
        let close = |id: &'static str,
                     label: &'static str,
                     icon: Option<IconName>,
                     cx: &mut Context<Self>| {
            button(id, label, NvButtonVariant::Ghost, icon, t).on_click(cx.listener(
                |this, _, _, cx| {
                    this.state.organization.dialog = None;
                    cx.notify();
                },
            ))
        };
        let body = if removing {
            div()
                .text_size(px(TEXT_CONTROL))
                .text_color(t.text_2)
                .child(
                    self.state
                        .selected_organization()
                        .map(|o| o.name.clone())
                        .unwrap_or_default(),
                )
                .into_any_element()
        } else {
            Input::new(&self.org_dialog_input).into_any_element()
        };
        let footer = actions()
            .child(close("org-dialog-cancel", "Cancel", None, cx))
            .child(
                button(
                    "org-dialog-submit",
                    submit,
                    if removing {
                        NvButtonVariant::Danger
                    } else {
                        NvButtonVariant::Primary
                    },
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.submit_organization_dialog(cx))),
            );
        Some(
            nv_dialog_overlay(
                title.to_owned(),
                Some(detail.to_owned().into()),
                460.0,
                body,
                Some(footer.into_any_element()),
                close("org-dialog-close", "", Some(IconName::Close), cx).into_any_element(),
                t,
            )
            .into_any_element(),
        )
    }

    fn pick_crew_file(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open crew file".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let text = cx
                .background_executor()
                .spawn(async move { crate::organization::read_crew_file(&path) })
                .await;
            let _ = this.update(cx, |app, cx| {
                match text {
                    Ok(text) => {
                        app.state.preview_crew_file(&text);
                    }
                    Err(reason) => app.state.status_banner = Some(reason.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_file(&mut self, name: String, content: Vec<u8>, cx: &mut Context<Self>) {
        let folder = std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join("Downloads"))
            .filter(|path| path.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let picked = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else {
                return;
            };
            let saved = cx
                .background_executor()
                .spawn(async move { std::fs::write(path, content) })
                .await;
            let _ = this.update(cx, |app, cx| {
                match saved {
                    Ok(()) => app.state.toast_message = Some("Saved".into()),
                    Err(_) => {
                        app.state.status_banner =
                            Some("Could not save the file there. Try another folder.".into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
