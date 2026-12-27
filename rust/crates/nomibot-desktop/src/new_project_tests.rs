use super::*;
use crate::organization::OrganizationTab;

impl DesktopAppState {
    fn submit_new_project(&mut self, name: &str, about: &str) -> bool {
        let Some(job) = self.start_new_project(name, about) else {
            return false;
        };
        let result = self.runtime.block_on(job).unwrap();
        self.finish_new_project(result)
    }
}

/// Never touches the real home folder.
fn app_with_form(parent: &std::path::Path) -> DesktopAppState {
    let mut app = DesktopAppState::boot_for_test();
    app.open_new_project();
    app.new_project.parent = Some(parent.to_string_lossy().into_owned());
    app
}

#[test]
fn a_code_project_opens_ready_for_work_with_its_crew_and_folder() {
    let parent = tempfile::tempdir().unwrap();
    let mut app = app_with_form(parent.path());
    app.new_project.kind = Some(ProjectKind::Website);
    // Someone new has no organization yet, and should not have to know about one.
    assert!(app.selected_organization().is_none());
    assert!(app.submit_new_project(" Warung Kopi ", " A page for my cafe "));

    let project = app.selected_project().unwrap().project.clone();
    assert_eq!(project.name, "Warung Kopi");
    assert_eq!(project.description, "A page for my cafe");
    assert_eq!(project.kind, Some(ProjectKind::Website));
    assert!(parent.path().join("warung-kopi").is_dir());
    assert_eq!(app.active_page, NavPage::Project);
    assert_eq!(app.toast_message.as_deref(), Some("Project created"));
    // The crew is already on it.
    assert_eq!(app.workspace.plans[0].plan.status, TaskStatus::InProgress);
    assert_eq!(app.workspace.plans[0].plan.description, "A page for my cafe");
    // The next form starts clean.
    assert_eq!(app.new_project.kind, NewProjectState::default().kind);
}

#[test]
fn a_creative_project_plans_the_same_kind_of_file_and_studio_agrees() {
    let parent = tempfile::tempdir().unwrap();
    for (kind, file) in [
        (ProjectKind::Presentation, ArtifactKind::Presentation),
        (ProjectKind::Video, ArtifactKind::Video),
        (ProjectKind::Design, ArtifactKind::Image),
        (ProjectKind::Document, ArtifactKind::Document),
    ] {
        let mut app = app_with_form(parent.path());
        app.new_project.kind = Some(kind);
        assert!(app.submit_new_project(kind.label(), ""));
        assert_eq!(app.active_page, NavPage::Project);
        let asked = app.ask_project("Announce the latte");
        if matches!(kind, ProjectKind::Video | ProjectKind::Design) {
            // These need an account that can make them, and say so before any work starts.
            assert!(!asked);
            let reason = app.status_banner.clone().unwrap();
            assert_eq!(reason, "Add an API key for OpenAI first.");
        } else {
            assert!(asked, "{:?}", app.status_banner);
            let made: Vec<_> = app.workspace.plans[0]
                .steps
                .iter()
                .filter_map(|s| s.deliverable.as_ref().map(|d| d.spec.kind))
                .collect();
            assert!(!made.is_empty() && made.iter().all(|k| *k == file));
        }

        app.open_organization(OrganizationTab::Studio);
        assert_eq!(app.organization.tab, OrganizationTab::Studio);
        assert_eq!(app.organization.studio_kind, Some(file));
        assert!(app.organization.has_studio_crew);
    }
}

#[test]
fn an_existing_folder_must_be_chosen_first_and_is_used_as_it_is() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("keep.txt"), "mine").unwrap();
    let mut app = app_with_form(folder.path());
    app.new_project.files = FilesFrom::ExistingFolder;
    assert!(!app.submit_new_project("Old site", ""));
    assert_eq!(app.status_banner.as_deref(), Some("Choose a folder first."));

    app.choose_project_folder(folder.path().to_path_buf());
    assert!(app.submit_new_project("Old site", ""));
    let saved = app.selected_project().unwrap().project.folder.clone();
    assert_eq!(
        saved.as_deref(),
        folder.path().canonicalize().unwrap().to_str()
    );
    assert!(folder.path().join("keep.txt").is_file());
}

#[test]
fn a_problem_is_shown_and_keeps_the_form() {
    let parent = tempfile::tempdir().unwrap();
    let mut app = app_with_form(parent.path());
    app.new_project.kind = Some(ProjectKind::Video);
    assert!(!app.submit_new_project("  ", " "));
    assert!(app.status_banner.is_some());
    assert_eq!(app.active_page, NavPage::NewProject);
    assert_eq!(app.new_project.kind, Some(ProjectKind::Video));
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
}

#[test]
fn choosing_where_a_new_folder_goes_keeps_the_new_folder_choice() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let mut app = app_with_form(first.path());
    app.choose_project_folder(second.path().to_path_buf());
    assert!(app.submit_new_project("Game", ""));
    assert!(second.path().join("game").is_dir());
}

#[test]
fn paths_in_the_home_folder_are_shown_short() {
    let home = Some(std::path::Path::new("/Users/sari"));
    assert_eq!(short_path("/Users/sari/Nomi", home), "~/Nomi");
    assert_eq!(short_path("/Users/sarin/x", home), "/Users/sarin/x");
    assert_eq!(short_path("/Volumes/a", None), "/Volumes/a");
}

#[test]
fn a_repository_needs_a_good_address_and_a_failed_copy_keeps_the_form() {
    let parent = tempfile::tempdir().unwrap();
    let mut app = app_with_form(parent.path());
    app.new_project.files = FilesFrom::Repository;
    assert!(app.start_new_project("Game", "").is_none());
    assert_eq!(
        app.status_banner.as_deref(),
        Some("Paste the address of your repository.")
    );
    for address in [
        "https://me:secret@example.com/game",
        "https://127.0.0.1:1/game.git",
    ] {
        app.new_project.repository = address.into();
        assert!(!app.submit_new_project("Game", ""));
        assert!(app.status_banner.is_some() && !app.new_project.creating);
        assert_eq!(app.new_project.repository, address);
        assert_eq!(app.active_page, NavPage::NewProject);
    }
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
}

#[test]
fn creating_happens_once_and_does_not_pull_someone_off_another_page() {
    let parent = tempfile::tempdir().unwrap();
    let mut app = app_with_form(parent.path());
    let job = app.start_new_project("Game", "").unwrap();
    assert!(app.start_new_project("Game", "").is_none());
    app.open_home();
    let result = app.runtime.block_on(job).unwrap();
    assert!(!app.finish_new_project(result));
    assert_eq!(app.active_page, NavPage::Home);
    assert_eq!(app.toast_message.as_deref(), Some("Project created"));
}

#[test]
fn only_a_request_is_needed() {
    let parent = tempfile::tempdir().unwrap();
    let mut app = app_with_form(parent.path());
    assert!(app.submit_new_project("", "Build a small game where a cup catches beans"));
    let project = app.selected_project().unwrap().project.clone();
    assert_eq!(project.name, "Small game");
    assert_eq!(project.kind, Some(ProjectKind::Game));
    assert!(parent.path().join("small-game").is_dir());
    assert_eq!(app.workspace.plans.len(), 1);
    assert!(app.open_draft().is_none() && app.status_banner.is_none());
}

#[test]
fn work_that_cannot_start_opens_the_project_and_says_why() {
    let parent = tempfile::tempdir().unwrap();
    let mut app = app_with_form(parent.path());
    assert!(app.submit_new_project("", "A video about coffee"));
    assert_eq!(app.active_page, NavPage::Project);
    assert!(app.workspace.plans.is_empty());
    let reason = app.status_banner.as_deref();
    assert_eq!(reason, Some("Add an API key for OpenAI first."));
}

#[test]
fn a_request_sent_from_home_opens_its_project() {
    let parent = tempfile::tempdir().unwrap();
    let mut app = DesktopAppState::boot_for_test();
    assert_eq!(app.active_page, NavPage::Home);
    app.choose_project_folder(parent.path().to_path_buf());
    assert!(app.submit_new_project("", "Build a small game"));
    assert_eq!(app.active_page, NavPage::Project);
    assert_eq!(app.workspace.plans[0].plan.status, TaskStatus::InProgress);

    // Sent from Home, but the person is somewhere else when it is ready.
    app.open_home();
    app.choose_project_folder(parent.path().to_path_buf());
    let job = app.start_new_project("", "Write a report").unwrap();
    app.open_new_project();
    let result = app.runtime.block_on(job).unwrap();
    assert!(!app.finish_new_project(result));
    assert_eq!(app.active_page, NavPage::NewProject);
}
