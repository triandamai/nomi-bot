use super::*;
use crate::organization::OrganizationDialog;

fn app_with(kind: ProjectKind, replies: &[&str]) -> DesktopAppState {
    let mut app = DesktopAppState::boot_for_test_with_replies(replies);
    app.open_new_project();
    // Keeps the folder with the test's own data instead of the real home folder.
    app.new_project.parent = None;
    app.new_project.kind = Some(kind);
    let job = app.start_new_project("Coffee Catch", "").unwrap();
    let result = app.runtime.block_on(job).unwrap();
    assert!(app.finish_new_project(result));
    app
}

impl DesktopAppState {
    /// A plan that waits, like one a person is changing.
    fn plan_first(&mut self, text: &str) -> bool {
        let project_id = self.organization.project_id.clone().unwrap();
        let instruction = text.into();
        self.dispatch(Command::ProposeWork {
            project_id,
            instruction,
        })
        .is_ok()
    }
}

fn work(app: &mut DesktopAppState) {
    let engine = app.engine.clone();
    app.runtime.block_on(async move {
        while engine
            .run_next_execution("w", 60_000)
            .await
            .unwrap()
            .is_some()
        {}
    });
    app.drain_streams();
}

fn status(app: &DesktopAppState) -> TaskStatus {
    app.workspace.plans.last().unwrap().plan.status
}

#[test]
fn a_request_puts_the_crew_to_work_without_another_press() {
    let mut app = app_with(ProjectKind::Game, &["Built.", "Tested.", "Good."]);
    assert_eq!(app.active_page, NavPage::Project);
    assert!(app.workspace.plans.is_empty());
    assert!(!app.ask_project("  "));
    assert!(app.ask_project("Make the cup bigger"));

    let plan = app.workspace.plans[0].clone();
    assert_eq!(plan.plan.description, "Make the cup bigger");
    assert_eq!(plan.plan.status, TaskStatus::InProgress);
    assert!(app.open_draft().is_none());
    // A second request comes after the first, as in any chat, and waits for it.
    assert!(app.ask_project("Add sounds"));
    let second = app.workspace.plans[1].plan.clone();
    assert_eq!(second.description, "Add sounds");
    assert!(app.waits_its_turn(&second.id) && !app.waits_its_turn(&plan.plan.id));

    work(&mut app);
    assert_eq!(app.workspace.plans[0].plan.status, TaskStatus::Succeeded);
    assert!(!app.waits_its_turn(&second.id));
    let answers: Vec<_> = app.workspace.plans[0]
        .steps
        .iter()
        .filter_map(|s| s.result.as_deref())
        .collect();
    assert_eq!(answers, ["Built.", "Tested.", "Good."]);
}

#[test]
fn a_plan_a_person_changes_still_waits_for_start() {
    let mut app = app_with(ProjectKind::Game, &["Built.", "Tested.", "Good."]);
    assert!(app.plan_first("Make the cup bigger"));
    let plan = app.open_draft().unwrap().clone();
    assert_eq!(plan_action(plan.plan.status), Some(PlanAction::Start));
    work(&mut app);
    assert_eq!(status(&app), TaskStatus::Pending);
    assert!(app.act_on_plan(&plan.plan.id, PlanAction::Start));
    assert!(app.open_draft().is_none());
    work(&mut app);
    assert_eq!(status(&app), TaskStatus::Succeeded);
}

#[test]
fn steps_can_be_removed_and_added_before_the_start() {
    let mut app = app_with(ProjectKind::Game, &[]);
    app.plan_first("A game");
    let id = app.open_draft().unwrap().plan.id.clone();
    assert!(app.remove_plan_step(&id, 2));
    assert!(!app.add_plan_step(&id, " "));
    assert!(app.add_plan_step(&id, "Write a how-to"));
    let titles: Vec<_> = app
        .open_draft()
        .unwrap()
        .steps
        .iter()
        .map(|s| s.task.title.clone())
        .collect();
    assert_eq!(titles, ["Build it", "Test it", "Write a how-to"]);
}

#[test]
fn stopped_and_failed_work_can_continue_from_the_chat() {
    let mut app = app_with(ProjectKind::Game, &["Built."]);
    app.plan_first("A game");
    let id = app.open_draft().unwrap().plan.id.clone();
    app.act_on_plan(&id, PlanAction::Start);
    assert!(app.act_on_plan(&id, PlanAction::Stop));
    assert_eq!(status(&app), TaskStatus::Cancelled);
    assert!(app.act_on_plan(&id, PlanAction::Continue));
    // Only the first step has an answer, so the second one fails.
    work(&mut app);
    assert_eq!(status(&app), TaskStatus::Failed);
    let plan = app.workspace.plans[0].clone();
    assert_eq!(
        DesktopAppState::stuck_agent(&plan),
        plan.steps[1]
            .task
            .assignee
            .as_ref()
            .map(|a| a.participant_id.as_str())
    );
    assert!(plan.steps[1].problem.is_some());
    assert!(app.act_on_plan(&id, PlanAction::Continue));
    assert_eq!(status(&app), TaskStatus::InProgress);
}

#[test]
fn files_follow_the_folder_and_stay_open_while_they_change() {
    let mut app = app_with(ProjectKind::Game, &[]);
    let folder = app.selected_project().unwrap().project.folder.clone();
    let folder = std::path::PathBuf::from(folder.unwrap());
    std::fs::write(folder.join("game.js"), "one").unwrap();
    app.show_result_tab(ResultTab::Files);
    assert_eq!(app.workspace.files.files, ["game.js"]);
    app.open_project_file("game.js");
    std::fs::write(folder.join("game.js"), "two").unwrap();
    app.refresh_organization();
    let open = app.workspace.file.as_ref().unwrap();
    assert_eq!(open.text.as_deref(), Some("two"));

    app.open_project_file("../secret");
    assert!(app.status_banner.is_some());
    std::fs::remove_dir_all(&folder).unwrap();
    app.refresh_organization();
    assert!(app.workspace.files_error.is_some() && app.workspace.file.is_none());
}

#[test]
fn the_newest_result_opens_by_itself_but_a_choice_is_kept() {
    let mut app = app_with(
        ProjectKind::Document,
        &["direction", "# Draft", "review", "# Final"],
    );
    assert!(app.ask_project("Announce the latte"));
    work(&mut app);
    assert_eq!(status(&app), TaskStatus::Succeeded);
    let open = app.organization.artifact.as_ref().unwrap();
    assert!(open.preview.excerpt.as_ref().unwrap().contains("Final"));

    // Going back to the list of files is not undone by the next refresh.
    app.organization.artifact = None;
    app.refresh_organization();
    assert!(app.organization.artifact.is_none());
}

#[test]
fn asking_for_changes_to_a_file_stays_in_the_project() {
    let mut app = app_with(
        ProjectKind::Document,
        &["direction", "# Draft", "review", "# Final"],
    );
    app.ask_project("Announce the latte");
    work(&mut app);
    let artifact_id = app.organization.artifact.as_ref().unwrap().artifact.id.clone();
    app.organization.dialog = Some(OrganizationDialog::RequestChanges { artifact_id });
    assert!(app.submit_organization_dialog("Shorter, please"));
    assert_eq!(app.active_page, NavPage::Project);
    assert_eq!(app.workspace.plans.len(), 2);
    assert_eq!(status(&app), TaskStatus::InProgress);
}

#[cfg(unix)]
#[test]
fn a_code_project_can_be_run_and_stopped_from_its_page() {
    use nomibot_engine::{RunState, RunTarget};
    let mut app = app_with(ProjectKind::Game, &[]);
    assert!(app.workspace.run_target.is_none() && !app.run_project());
    let folder = app.selected_project().unwrap().project.folder.clone();
    let main = std::path::PathBuf::from(folder.unwrap()).join("main.py");
    std::fs::write(&main, "import time\nprint('hello http://localhost:4100')\ntime.sleep(60)").unwrap();
    app.refresh_organization();
    assert!(matches!(
        &app.workspace.run_target,
        Some(RunTarget::Command { command, .. }) if command == "python3 main.py"
    ));
    assert!(app.run_project());
    let wait = |app: &mut DesktopAppState, done: &dyn Fn(&nomibot_engine::ProjectRun) -> bool| {
        for _ in 0..200 {
            app.poll_project_run();
            if app.workspace.run.as_ref().is_some_and(done) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("never happened: {:?}", app.workspace.run);
    };
    wait(&mut app, &|run| run.lines == ["hello http://localhost:4100"]);
    // Nothing new, so nothing is drawn again.
    assert!(!app.poll_project_run());

    // It keeps running while the person looks elsewhere.
    let id = app.organization.project_id.clone().unwrap();
    app.go_to(NavPage::Home);
    assert!(!app.poll_project_run());
    app.open_project(&id);
    assert_eq!(app.workspace.run.as_ref().unwrap().state, RunState::Running);
    app.show_site();
    let shown = WebTarget::Address("http://localhost:4100/".into());
    assert_eq!(app.workspace.web, Some(shown));
    app.stop_project();
    wait(&mut app, &|run| run.state == RunState::Stopped);
    // A stopped program has nothing to show.
    assert!(app.workspace.web.is_none());

    // A changed way to start is shown before it can be used.
    std::fs::remove_file(&main).unwrap();
    assert!(!app.run_project());
    assert!(app.status_banner.is_some() && app.workspace.run_target.is_none());
}

#[test]
fn creative_projects_have_nothing_to_run() {
    let mut app = app_with(ProjectKind::Document, &[]);
    let folder = app.selected_project().unwrap().project.folder.clone();
    std::fs::write(std::path::Path::new(&folder.unwrap()).join("main.py"), "").unwrap();
    app.refresh_organization();
    assert!(app.workspace.run_target.is_none());
}

fn add_file(app: &mut DesktopAppState, kind: ArtifactKind, media_type: &str, content: &[u8]) {
    let project_id = app.organization.project_id.clone().unwrap();
    let participant_id = app.owner_id();
    app.dispatch(Command::CreateArtifact {
        project_id,
        participant_id,
        participant_kind: ParticipantKind::OrganizationMember,
        title: "Latte launch".into(),
        kind,
        media_type: media_type.into(),
        content: content.to_vec(),
        provenance: ArtifactProvenance {
            execution_id: None,
            agent_id: None,
            capability: CapabilityId::DocumentCreate,
        },
        input_artifacts: Vec::new(),
    })
    .unwrap();
    app.refresh_organization();
}

#[test]
fn a_presentation_shows_one_slide_at_a_time() {
    let mut app = app_with(ProjectKind::Presentation, &[]);
    let html = slides_to_html("Latte launch", "# One\n---\n# Two");
    add_file(&mut app, ArtifactKind::Presentation, "text/html", html.as_bytes());
    let shown = |app: &DesktopAppState| {
        let open = app.organization.artifact.as_ref().unwrap();
        (open.slide, open.slides.len())
    };
    assert_eq!(shown(&app), (0, 2));
    app.turn_slide(-1);
    assert_eq!(shown(&app), (0, 2));
    app.turn_slide(1);
    app.turn_slide(1);
    // News from the crew does not turn the page back.
    app.refresh_organization();
    assert_eq!(shown(&app), (1, 2));
}

#[test]
fn video_can_be_played_while_it_waits_for_review() {
    let mut app = app_with(ProjectKind::Video, &[]);
    assert!(app.playable_file().is_none());
    add_file(&mut app, ArtifactKind::Video, "video/mp4", b"frames");
    let artifact = app.organization.artifact.as_ref().unwrap().artifact.clone();
    let requester_id = app.owner_id();
    app.dispatch(Command::RequestArtifactApproval {
        artifact_id: artifact.id,
        version: artifact.current_version,
        requester_id,
        requester_kind: ParticipantKind::OrganizationMember,
    })
    .unwrap();
    assert!(app.export_open_artifact().is_none());
    let path = app.playable_file().unwrap();
    assert_eq!(path.file_name().unwrap(), "latte-launch.mp4");
    assert!(path.starts_with(app.engine.storage.data_dir()));
    assert_eq!(std::fs::read(&path).unwrap(), b"frames");

    // Only the newest copy is kept, and pages are never opened this way.
    add_file(&mut app, ArtifactKind::Audio, "audio/mpeg", b"voice");
    let voice = app.playable_file().unwrap();
    assert!(voice.exists() && !path.exists());
    add_file(&mut app, ArtifactKind::Other, "text/html", b"<script>");
    assert!(app.playable_file().is_none());
}

#[test]
fn a_page_shows_inside_the_project_until_it_is_closed() {
    let mut app = app_with(ProjectKind::Website, &[]);
    app.show_site();
    assert!(app.workspace.web.is_none());
    let folder = app.selected_project().unwrap().project.folder.clone();
    let folder = std::path::PathBuf::from(folder.unwrap());
    std::fs::write(folder.join("index.html"), "<h1>Hi</h1>").unwrap();
    app.refresh_organization();
    // Nothing the crew made opens without a press.
    assert!(app.workspace.web.is_none());
    app.show_site();
    assert_eq!(app.workspace.web, Some(WebTarget::Page { folder: folder.clone() }));
    assert!(app.web_is_on_top());

    // The system draws it above everything, so it steps aside.
    app.command_palette_open = true;
    assert!(!app.web_is_on_top());
    app.command_palette_open = false;
    app.model_picker_open = true;
    assert!(!app.web_is_on_top());
    app.model_picker_open = false;
    app.organization.dialog = Some(OrganizationDialog::NewOrganization);
    assert!(!app.web_is_on_top());
    app.organization.dialog = None;
    app.show_result_tab(ResultTab::Files);
    assert!(!app.web_is_on_top() && app.workspace.web.is_some());
    app.show_result_tab(ResultTab::Preview);
    assert!(app.web_is_on_top());

    assert!(app.close_top_layer());
    assert!(app.workspace.web.is_none() && !app.web_is_on_top());
    app.show_site();
    std::fs::remove_file(folder.join("index.html")).unwrap();
    app.refresh_organization();
    assert!(app.workspace.web.is_none());
}

#[test]
fn a_video_plays_inside_the_project_and_makes_way_for_the_next_file() {
    let mut app = app_with(ProjectKind::Video, &[]);
    app.show_media();
    assert!(app.workspace.web.is_none());
    add_file(&mut app, ArtifactKind::Video, "video/mp4", b"frames");
    app.show_media();
    assert!(matches!(&app.workspace.web, Some(WebTarget::Media { video: true, .. })));
    app.refresh_organization();
    assert!(app.workspace.web.is_some());
    add_file(&mut app, ArtifactKind::Audio, "audio/mpeg", b"voice");
    assert!(app.workspace.web.is_none());
}

/// A document whose first version waits for a review.
fn waiting_for_review() -> DesktopAppState {
    let mut app = app_with(
        ProjectKind::Document,
        &["direction", "# Draft", "review", "# Final", "# Shorter"],
    );
    assert!(app.ask_project("Announce the latte"));
    work(&mut app);
    app
}

#[test]
fn a_finished_result_is_ready_and_saving_it_is_the_approval() {
    let mut app = waiting_for_review();
    assert_eq!(app.result_status(), Some(ResultStatus::Done));
    assert!(app.open_questions().is_empty());
    // The engine still keeps files nobody agreed to from leaving.
    assert!(app.export_open_artifact().is_none());
    let (name, content) = app.save_open_artifact().unwrap();
    assert!(name.ends_with(".md") && content.starts_with(b"# Final"));
    assert!(app.project_decisions().is_empty());
    assert!(app.save_open_artifact().is_some());
    assert_eq!(app.active_page, NavPage::Project);
}

#[test]
fn using_a_tool_with_reach_is_still_asked() {
    let mut app = waiting_for_review();
    let project_id = app.organization.project_id.clone().unwrap();
    let tool = PendingDecision {
        project_id,
        title: "npm test".into(),
        requested_at_ms: 1,
        kind: DecisionKind::Tool {
            request_id: "r".into(),
            tool_name: "run_command".into(),
        },
    };
    let overview = app.organization.overview.as_mut().unwrap();
    overview.decisions.push(tool.clone());
    assert_eq!(app.open_questions(), [tool]);
    assert_eq!(app.result_status(), Some(ResultStatus::WaitingForYou));
}

#[test]
fn a_message_about_a_finished_file_makes_its_next_version() {
    let mut app = waiting_for_review();
    let before = app.organization.artifact.as_ref().unwrap().artifact.clone();
    assert!(app.ask_project("Make it shorter"));
    // The version it replaces no longer waits for an answer.
    assert!(app.project_decisions().is_empty());
    work(&mut app);
    let after = &app.organization.artifact.as_ref().unwrap();
    assert_eq!(after.artifact.id, before.id);
    assert_eq!(after.artifact.current_version, before.current_version + 1);
    assert!(after.preview.excerpt.as_ref().unwrap().contains("Shorter"));
}

#[test]
fn asking_for_changes_happens_in_the_chat_and_settles_the_review() {
    let mut app = waiting_for_review();
    let artifact = app.organization.artifact.as_ref().unwrap().artifact.id.clone();
    app.workspace.changing = Some(artifact);
    assert!(!app.send_changes("  "));
    assert!(app.workspace.changing.is_some());
    assert!(app.send_changes("Make it shorter"));
    assert!(app.workspace.changing.is_none());
    // The version it replaces no longer asks for an answer.
    assert!(app.project_decisions().is_empty());
    assert_eq!(app.active_page, NavPage::Project);
    assert_eq!(app.result_status(), Some(ResultStatus::Working));
    // Escape leaves the form before it leaves anything else.
    app.workspace.changing = Some("x".into());
    assert!(app.close_top_layer());
    assert!(app.workspace.changing.is_none());
}

#[test]
fn changes_to_a_plan_can_be_undone() {
    let mut app = app_with(ProjectKind::Game, &[]);
    app.plan_first("A game");
    let id = app.open_draft().unwrap().plan.id.clone();
    assert!(!app.can_undo_plan(&id));
    app.remove_plan_step(&id, 0);
    app.add_plan_step(&id, "Draw a logo");
    assert!(app.can_undo_plan(&id));
    assert!(app.undo_plan_changes(&id));
    let titles: Vec<_> = app
        .open_draft()
        .unwrap()
        .steps
        .iter()
        .map(|s| s.task.title.clone())
        .collect();
    assert_eq!(titles, ["Build it", "Test it", "Check it"]);
    assert!(!app.can_undo_plan(&id));
}

#[test]
fn a_stopped_plan_says_which_steps_never_began_and_can_be_changed() {
    let mut app = app_with(ProjectKind::Game, &["Built."]);
    app.plan_first("A game");
    let id = app.open_draft().unwrap().plan.id.clone();
    app.act_on_plan(&id, PlanAction::Start);
    assert_eq!(app.result_status(), Some(ResultStatus::Working));
    app.act_on_plan(&id, PlanAction::Stop);
    let labels = |app: &DesktopAppState| -> Vec<_> {
        let plan = app.workspace.plans.last().unwrap();
        plan.steps.iter().map(|s| step_label(s).0).collect()
    };
    assert_eq!(labels(&app), ["Stopped", "Next", "Next"]);
    assert_eq!(app.result_status(), Some(ResultStatus::Stopped));

    // A started plan stays as it was, so changing it makes a new one that waits.
    assert!(app.copy_plan(&id, false));
    assert_eq!(app.workspace.plans.len(), 2);
    assert_eq!(app.open_draft().unwrap().steps.len(), 3);
    assert_eq!(app.open_draft().unwrap().plan.description, "A game");
    // Doing the same again needs no second press.
    assert!(app.copy_plan(&id, true));
    assert_eq!(status(&app), TaskStatus::InProgress);
}

#[test]
fn long_answers_are_shortened_until_asked_for() {
    let long = "kopi ".repeat(400);
    assert_eq!(short_answer("Built."), None);
    let short = short_answer(&long).unwrap();
    assert!(short.ends_with('…') && short.chars().count() < 700);
    let lines = short_answer(&"a\n".repeat(40)).unwrap();
    assert!(lines.lines().count() <= 13);
}

#[test]
fn a_member_is_only_given_a_role_that_is_known() {
    assert_eq!(role_tag("Engineer", "Engineer"), None);
    assert_eq!(role_tag("Engineer", " "), None);
    assert_eq!(role_tag("Mika", "Engineer").as_deref(), Some("Engineer"));
}

#[test]
fn a_plan_of_one_step_does_not_repeat_the_request() {
    let mut app = app_with(ProjectKind::Game, &[]);
    app.plan_first("A game about beans");
    let mut plan = app.open_draft().unwrap().clone();
    assert_eq!(step_title(&plan, &plan.steps[0]), "Build it");
    plan.steps.truncate(1);
    plan.steps[0].task.title = plan.plan.title.clone();
    assert_eq!(step_title(&plan, &plan.steps[0]), "Do what you asked for");
}

#[test]
fn a_project_without_a_folder_can_be_given_one() {
    let mut app = app_with(ProjectKind::Game, &[]);
    let organization_id = app.selected_project().unwrap().project.organization_id.clone();
    app.dispatch(Command::CreateProject {
        organization_id,
        department_id: None,
        name: "Old one".into(),
        description: String::new(),
    })
    .unwrap();
    let overview = app.organization.overview.as_ref().unwrap();
    let old = overview.projects.iter().find(|p| p.project.name == "Old one");
    let id = old.unwrap().project.id.clone();
    app.open_project(&id);
    app.show_result_tab(ResultTab::Files);
    assert!(app.selected_project().unwrap().project.folder.is_none());

    assert!(!app.set_project_folder(Some("/".into())));
    assert!(app.status_banner.is_some());
    // Kept with the test's own data instead of the real home folder.
    app.new_project.parent = None;
    assert!(app.set_project_folder(None));
    let folder = app.selected_project().unwrap().project.folder.clone().unwrap();
    std::fs::write(std::path::Path::new(&folder).join("a.txt"), "hi").unwrap();
    app.refresh_organization();
    assert_eq!(app.workspace.files.files, ["a.txt"]);
}

#[test]
fn a_message_can_go_to_one_crew_member_until_another_is_chosen() {
    let mut app = app_with(ProjectKind::Game, &["Blue is calm.", "Built.", "Tested.", "Good."]);
    let names: Vec<_> = app.project_members().into_iter().map(|m| m.name).collect();
    assert_eq!(names, ["Engineer", "QA Engineer", "Reviewer"]);
    assert!(app.asked_member().is_none());

    let engineer = app.project_members()[0].agent_id.clone();
    app.workspace.choosing = true;
    app.ask_only(Some(engineer.clone()));
    assert!(!app.workspace.choosing);
    assert!(app.ask_project("Why is the cup blue?"));
    let plan = app.workspace.plans.last().unwrap();
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].task.assignee.as_ref().unwrap().participant_id, engineer);
    // The talk with them goes on.
    assert_eq!(app.asked_member().unwrap().name, "Engineer");
    work(&mut app);
    assert_eq!(status(&app), TaskStatus::Succeeded);

    app.ask_only(None);
    assert!(app.ask_project("Make the cup bigger"));
    assert_eq!(app.workspace.plans.last().unwrap().steps.len(), 3);

    // Escape closes the list and keeps the choice. Another visit starts with everyone.
    app.ask_only(Some(engineer));
    app.workspace.choosing = true;
    assert!(app.close_top_layer());
    assert!(!app.workspace.choosing && app.asked_member().is_some());
    let project = app.organization.project_id.clone().unwrap();
    app.open_project(&project);
    assert!(app.asked_member().is_none());
}
