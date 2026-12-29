use super::*;
use crate::organization::OrganizationTab;
use crate::state::NavPage;

fn app_with_work() -> DesktopAppState {
    let mut app = DesktopAppState::boot_for_test_with_replies(&["Test reply from Nomi!"; 12]);
    app.open_organization(OrganizationTab::Overview);
    assert!(app.create_organization("Acme"));
    assert!(app.create_project("Launch"));
    assert!(app.install_studio_crew());
    assert!(app.start_production(ArtifactKind::Document, "Announce the launch."));
    app
}

fn finish(app: &mut DesktopAppState) {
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

#[test]
fn the_app_opens_on_home_without_pretend_work() {
    let app = DesktopAppState::boot_for_test();
    assert_eq!(app.active_page, NavPage::Home);
    assert!(app.home.is_empty());
    let console: String = app.console_logs.iter().map(|l| l.text.clone()).collect();
    assert!(!console.contains("passed") && !console.contains("large-video"));
}

#[test]
fn home_follows_work_from_every_organization() {
    let mut app = app_with_work();
    assert!(app.create_organization("Other"));
    app.open_home();
    assert_eq!(app.home.running.len(), 1);
    assert_eq!(app.home.running[0].title, "Announce the launch.");
    assert_eq!(app.home.running[0].project, "Launch");

    finish(&mut app);
    assert!(app.home.running.is_empty());
    assert_eq!(app.home.decisions.len(), 1);
    assert_eq!(app.home.files.len(), 1);

    let decision = app.home.decisions[0].decision.clone();
    assert!(app.decide(&decision, true));
    assert!(app.home.decisions.is_empty());
}

#[test]
fn work_that_failed_stays_visible() {
    let mut app = DesktopAppState::boot_for_test_with_replies(&[]);
    app.open_organization(OrganizationTab::Overview);
    assert!(app.create_organization("Acme"));
    assert!(app.create_project("Launch"));
    assert!(app.install_studio_crew());
    assert!(app.assign_work("Check the numbers"));
    finish(&mut app);
    app.open_home();
    assert_eq!(app.home.failed.len(), 1);
    assert_eq!(app.home.failed[0].title, "Check the numbers");
}

#[test]
fn opening_from_home_switches_to_the_right_organization() {
    let mut app = app_with_work();
    finish(&mut app);
    let acme = app.organization.selected_id.clone();
    let plan = app.selected_project().unwrap().plans[0].id.clone();
    assert!(app.create_organization("Other"));
    app.open_home();
    let file = app.home.files[0].clone();

    app.show_file(&file.organization_id, &file.item.id);
    assert_eq!(app.active_page, NavPage::Organization);
    assert_eq!(app.organization.selected_id, acme);
    assert_eq!(
        app.organization.artifact.as_ref().unwrap().artifact.id,
        file.item.id
    );

    app.open_home();
    app.show_plan(&file.organization_id, &file.item.project_id, &plan);
    assert_eq!(app.organization.tab, OrganizationTab::Work);
    assert_eq!(app.organization.plan.as_ref().unwrap().plan.id, plan);
}

#[test]
fn a_question_asked_in_chat_is_waiting_on_home() {
    let mut app = DesktopAppState::boot_for_test();
    let ask = |app: &DesktopAppState, id: &str, conversation: &str| {
        app.engine
            .storage
            .insert_approval(
                id,
                "atlas",
                conversation,
                "main",
                "write_file",
                "Save notes.md",
                None,
                None,
                None,
                None,
            )
            .unwrap();
    };
    ask(&app, "a", "atlas");
    ask(&app, "b", "launch-room");
    app.open_home();
    assert_eq!(app.home.chats.len(), 2);

    let chats = std::mem::take(&mut app.home.chats);
    app.show_chat(&chats[0]);
    assert_eq!(app.active_page, NavPage::Chats);
    assert_eq!(app.selected_thread_id.as_deref(), Some("main"));
    app.show_chat(&chats[1]);
    assert_eq!(app.active_page, NavPage::Channels);
}

#[test]
fn work_made_from_one_request_asks_nothing_and_opens_in_its_project() {
    let mut app = DesktopAppState::boot_for_test_with_replies(&["go", "# A", "ok", "# B"]);
    app.open_new_project();
    app.new_project.parent = None;
    let job = app.start_new_project("", "Write a report about beans").unwrap();
    let done = app.runtime.block_on(job).unwrap();
    assert!(app.finish_new_project(done));
    finish(&mut app);
    app.open_home();
    assert!(app.home.decisions.is_empty());
    let (file, plan) = (app.home.files[0].clone(), app.home.finished[0].clone());

    app.show_file(&file.organization_id, &file.item.id);
    assert_eq!(app.active_page, NavPage::Project);
    let open = app.organization.artifact.as_ref().unwrap();
    assert_eq!(open.artifact.id, file.item.id);
    app.open_home();
    app.show_plan(&plan.organization_id, &plan.project_id, &plan.id);
    assert_eq!(app.active_page, NavPage::Project);
    assert_eq!(app.workspace.plans[0].plan.id, plan.id);
}
