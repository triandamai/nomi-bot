use super::*;
use crate::organization::OrganizationTab;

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
    app.new_project.kind = ProjectKind::Website;
    // Someone new has no organization yet, and should not have to know about one.
    assert!(app.selected_organization().is_none());
    assert!(app.submit_new_project(" Warung Kopi ", " A page for my cafe "));

    let project = app.selected_project().unwrap().project.clone();
    assert_eq!(project.name, "Warung Kopi");
    assert_eq!(project.description, "A page for my cafe");
    assert_eq!(project.kind, Some(ProjectKind::Website));
    assert!(parent.path().join("warung-kopi").is_dir());
    assert_eq!(app.active_page, NavPage::Organization);
    assert_eq!(app.organization.tab, OrganizationTab::Work);
    assert_eq!(app.toast_message.as_deref(), Some("Project created"));
    // The next form starts clean.
    assert_eq!(app.new_project.kind, NewProjectState::default().kind);
}

#[test]
fn a_creative_project_opens_studio_on_the_same_kind_of_file() {
    let parent = tempfile::tempdir().unwrap();
    for (kind, file) in [
        (ProjectKind::Presentation, ArtifactKind::Presentation),
        (ProjectKind::Video, ArtifactKind::Video),
        (ProjectKind::Design, ArtifactKind::Image),
        (ProjectKind::Document, ArtifactKind::Document),
    ] {
        let mut app = app_with_form(parent.path());
        app.new_project.kind = kind;
        assert!(app.submit_new_project(kind.label(), ""));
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
    app.new_project.use_existing = true;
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
    app.new_project.kind = ProjectKind::Video;
    assert!(!app.submit_new_project("  ", "x"));
    assert!(app.status_banner.is_some());
    assert_eq!(app.active_page, NavPage::NewProject);
    assert_eq!(app.new_project.kind, ProjectKind::Video);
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
