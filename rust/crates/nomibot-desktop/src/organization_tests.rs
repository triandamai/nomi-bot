use super::*;

fn app() -> DesktopAppState {
    let mut app = DesktopAppState::boot_for_test_with_replies(&["Test reply from Nomi!"; 12]);
    app.open_organization(OrganizationTab::Overview);
    app
}

/// A project with only a name, for tests that are about something else.
impl DesktopAppState {
    pub fn create_project(&mut self, name: &str) -> bool {
        let Some(organization_id) = self.organization.selected_id.clone() else {
            return self.refuse("Create an organization first.");
        };
        let command = Command::StartProject {
            draft: ProjectDraft {
                organization_id,
                department_id: None,
                name: name.trim().into(),
                description: String::new(),
                kind: None,
                folder: ProjectFolder::New { parent: None },
            },
        };
        let Some(id) = self.organization_command(command, "Project created") else {
            return false;
        };
        self.select_project(&id);
        true
    }
}

fn app_with_project() -> DesktopAppState {
    let mut app = app();
    assert!(app.create_organization("Acme"));
    assert!(app.create_project("Launch"));
    app
}

fn app_with_studio() -> DesktopAppState {
    let mut app = app_with_project();
    assert!(app.install_studio_crew());
    app
}

fn run_queued_work(app: &mut DesktopAppState) {
    let engine = app.engine.clone();
    app.runtime.block_on(async move {
        while engine
            .run_next_execution("test-worker", 60_000)
            .await
            .unwrap()
            .is_some()
        {}
    });
    app.drain_streams();
}

fn overview(app: &DesktopAppState) -> &OrganizationOverview {
    app.organization.overview.as_ref().expect("overview loaded")
}

#[test]
fn a_new_organization_opens_with_its_first_project() {
    let mut app = app();
    let before = app.organization.organizations.len();
    assert!(app.create_organization("Acme"));
    assert_eq!(app.organization.organizations.len(), before + 1);
    assert_eq!(app.selected_organization().unwrap().name, "Acme");
    assert!(overview(&app).projects.is_empty());
    assert!(app.selected_project().is_none());

    assert!(app.create_project("Launch"));
    assert_eq!(app.selected_project().unwrap().project.name, "Launch");
}

#[test]
fn blank_names_are_refused_without_closing_the_dialog() {
    let mut app = app();
    app.organization.dialog = Some(OrganizationDialog::NewOrganization);
    app.submit_organization_dialog("   ");
    assert!(app.organization.dialog.is_some());
    assert!(app.status_banner.is_some());

    app.submit_organization_dialog("Acme");
    assert!(app.organization.dialog.is_none());
    assert!(app.status_banner.is_none());
}

#[test]
fn the_example_can_be_added_and_removed() {
    let mut app = app();
    let before = app.organization.organizations.clone();
    assert!(app.add_example_organization());
    assert!(overview(&app).projects.len() > 1);
    let example = app.organization.selected_id.clone();

    app.organization.dialog = Some(OrganizationDialog::RemoveOrganization);
    app.submit_organization_dialog("");
    assert_eq!(app.organization.organizations, before);
    assert_ne!(app.organization.selected_id, example);
    assert!(app.organization.plan.is_none());
}

#[test]
fn assigned_work_opens_its_plan_and_reports_the_result() {
    let mut app = app_with_studio();
    assert!(!app.assign_work("  "));
    assert!(app.assign_work("Check the numbers"));
    let plan = app.organization.plan.as_ref().unwrap();
    assert_eq!(plan.plan.title, "Check the numbers");
    assert_eq!(app.organization.tab, OrganizationTab::Work);

    run_queued_work(&mut app);
    let plan = app.organization.plan.as_ref().unwrap();
    assert_eq!(plan.plan.status, TaskStatus::Succeeded);
    assert_eq!(
        plan.steps[0].result.as_deref(),
        Some("Test reply from Nomi!")
    );
    assert_eq!(overview(&app).projects[0].finished_steps, 1);
}

#[test]
fn waiting_example_plans_start_on_request() {
    let mut app = app();
    assert!(app.add_example_organization());
    let plans: Vec<Task> = overview(&app)
        .projects
        .iter()
        .flat_map(|p| p.plans.clone())
        .collect();
    assert!(plans.iter().all(|p| p.status == TaskStatus::Pending));

    // Video needs an account that is not connected, so it says so and stays put.
    let video = plans.iter().find(|p| p.title.contains("video")).unwrap();
    app.open_plan(&video.id);
    assert!(!app.start_open_plan());
    assert!(app.status_banner.as_ref().unwrap().contains("API key"));

    let build = plans
        .iter()
        .find(|p| app.project_name(&p.project_id) == "Build a product")
        .unwrap();
    app.open_plan(&build.id);
    assert!(app.organization.plan.is_some());
    assert!(app.start_open_plan(), "{:?}", app.status_banner);
    assert_eq!(
        app.organization.plan.as_ref().unwrap().plan.status,
        TaskStatus::InProgress
    );
}

#[test]
fn finished_files_can_be_previewed_approved_and_saved() {
    let mut app = app_with_studio();
    assert!(app.start_production(ArtifactKind::Document, "Announce the launch."));
    run_queued_work(&mut app);
    let artifact = overview(&app).artifacts[0].clone();
    let decision = overview(&app).decisions[0].clone();

    app.open_artifact(&artifact.id);
    let open = app.organization.artifact.as_ref().unwrap();
    assert_eq!(open.artifact.id, artifact.id);
    assert_eq!(
        open.preview.excerpt.as_deref(),
        Some("Test reply from Nomi!")
    );

    assert!(app.decide(&decision, true));
    assert!(overview(&app).decisions.is_empty());

    let (name, bytes) = app.export_open_artifact().unwrap();
    assert!(name.ends_with(".md"));
    assert_eq!(bytes, b"Test reply from Nomi!");
}

#[test]
fn asking_for_changes_starts_a_revision() {
    let mut app = app_with_studio();
    assert!(app.start_production(ArtifactKind::Document, "Announce the launch."));
    run_queued_work(&mut app);
    let artifact = overview(&app).artifacts[0].clone();
    app.organization.dialog = Some(OrganizationDialog::RequestChanges {
        artifact_id: artifact.id.clone(),
    });
    app.submit_organization_dialog("Make it shorter");
    assert!(app.organization.dialog.is_none());
    run_queued_work(&mut app);
    assert!(overview(&app).artifacts[0].current_version > artifact.current_version);
}

#[test]
fn a_plan_can_repeat_pause_and_wait_for_approval() {
    let mut app = app_with_studio();
    assert!(app.assign_work("Check the numbers"));
    assert!(app.repeat_open_plan(RepeatEvery::Day));
    assert_eq!(app.organization.tab, OrganizationTab::Automations);
    let saved = app.organization.automations.as_ref().unwrap().automations[0].clone();
    assert!(saved.enabled && saved.require_approval);
    assert!(matches!(
        saved.trigger,
        AutomationTrigger::Interval {
            every_minutes: 1440
        }
    ));

    assert!(app.run_automation(&saved.id));
    let decision = overview(&app).decisions[0].clone();
    assert!(matches!(decision.kind, DecisionKind::AutomationRun { .. }));
    assert!(app.decide(&decision, false));
    assert!(overview(&app).decisions.is_empty());

    assert!(app.set_automation_enabled(&saved, false));
    assert!(!app.organization.automations.as_ref().unwrap().automations[0].enabled);
    assert!(app.delete_automation(&saved.id));
    assert!(app
        .organization
        .automations
        .as_ref()
        .unwrap()
        .automations
        .is_empty());
}

#[test]
fn a_shared_crew_is_previewed_before_it_is_installed() {
    let mut app = app_with_studio();
    let (name, file) = app.share_crew("Launch Crew").unwrap();
    assert_eq!(name, "launch-crew-1.0.0.json");
    let (next, _) = app.share_crew("Launch Crew").unwrap();
    assert_eq!(next, "launch-crew-1.0.1.json");

    assert!(app.create_project("Second"));
    assert!(app.preview_crew_file(&file));
    let preview = app.organization.crew_preview.as_ref().unwrap();
    assert_eq!(preview.preview.package.name, "Launch Crew");
    assert!(overview(&app).crew.iter().all(|c| c.project_ids.len() == 1));

    assert!(app.install_previewed_crew());
    assert!(app.organization.crew_preview.is_none());
    let project_id = app.organization.project_id.clone().unwrap();
    assert!(overview(&app)
        .crew
        .iter()
        .any(|c| c.project_ids.contains(&project_id)));
}

#[test]
fn a_damaged_crew_file_is_refused_with_a_reason() {
    let mut app = app_with_studio();
    let (_, file) = app.share_crew("Launch Crew").unwrap();
    assert!(!app.preview_crew_file(&file.replace("Launch Crew", "Lunch Crew")));
    assert!(app.organization.crew_preview.is_none());
    assert!(app.status_banner.is_some());
}

#[test]
fn switching_projects_leaves_nothing_from_the_last_one_open() {
    let mut app = app_with_studio();
    assert!(app.assign_work("Check the numbers"));
    assert!(app.create_project("Second"));
    assert!(app.organization.plan.is_none());
    assert_eq!(app.selected_project().unwrap().project.name, "Second");
}

#[test]
fn labels_are_written_for_people() {
    assert_eq!(task_status_label(TaskStatus::InProgress), "Working");
    assert_eq!(
        artifact_kind_label(ArtifactKind::SocialContent),
        "Social posts"
    );
    assert_eq!(
        trigger_label(AutomationTrigger::Interval {
            every_minutes: 1440
        }),
        "Every day"
    );
    assert_eq!(
        trigger_label(AutomationTrigger::Interval { every_minutes: 90 }),
        "Every 90 minutes"
    );
    assert_eq!(
        trigger_label(AutomationTrigger::Daily { utc_minute: 545 }),
        "Every day at 09:05 UTC"
    );
    assert_eq!(age_label(1_000, 30_000), "Just now");
    assert_eq!(age_label(0, 3 * 3_600_000), "3h ago");
}

#[test]
fn studio_knows_whether_its_crew_is_in_the_project() {
    let mut app = app_with_project();
    app.open_organization(OrganizationTab::Studio);
    assert!(!app.organization.has_studio_crew);
    assert!(app.install_studio_crew());
    assert!(app.organization.has_studio_crew);
    assert!(app.create_project("Second"));
    assert!(!app.organization.has_studio_crew);
}

#[test]
fn oversized_or_unreadable_crew_files_are_not_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("crew.json");
    assert!(read_crew_file(&path).is_err());
    std::fs::write(&path, vec![b'a'; MAX_CREW_FILE_BYTES as usize + 1]).unwrap();
    assert!(read_crew_file(&path).is_err());
    std::fs::write(&path, "{}").unwrap();
    assert_eq!(read_crew_file(&path).unwrap(), "{}");
}

#[test]
fn changing_tabs_closes_the_open_file() {
    let mut app = app_with_studio();
    assert!(app.start_production(ArtifactKind::Document, "Announce the launch."));
    run_queued_work(&mut app);
    let id = overview(&app).artifacts[0].id.clone();
    app.open_artifact(&id);
    assert!(app.organization.artifact.is_some());
    app.open_organization(OrganizationTab::Crew);
    assert!(app.organization.artifact.is_none());
}

#[test]
fn automations_say_when_they_need_someone_on_any_page() {
    let mut app = app_with_studio();
    assert!(app.assign_work("Check the numbers"));
    assert!(app.repeat_open_plan(RepeatEvery::Day));
    let id = app.organization.automations.as_ref().unwrap().automations[0]
        .id
        .clone();
    app.drain_streams();
    app.active_page = NavPage::Home;
    app.status_banner = None;

    assert!(app.run_automation(&id));
    app.drain_streams();
    assert_eq!(
        app.status_banner.as_deref(),
        Some("Check the numbers is waiting for your approval.")
    );
}

#[test]
fn a_new_project_has_a_folder_for_its_whole_crew() {
    let app = app_with_project();
    let folder = app.selected_project().unwrap().project.folder.clone();
    assert!(std::path::Path::new(&folder.unwrap()).is_dir());
}
