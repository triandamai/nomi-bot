use super::*;
use crate::state::NavPage;

fn start(app: &mut DesktopAppState, name: &str, request: &str, kind: ProjectKind) -> String {
    app.open_new_project();
    app.new_project.parent = None;
    app.new_project.kind = Some(kind);
    let job = app.start_new_project(name, request).unwrap();
    let done = app.runtime.block_on(job).unwrap();
    assert!(app.finish_new_project(done), "{:?}", app.status_banner);
    app.organization.project_id.clone().unwrap()
}

fn finish(app: &mut DesktopAppState) {
    let engine = app.engine.clone();
    app.runtime.block_on(async move {
        while engine.run_next_execution("w", 60_000).await.unwrap().is_some() {}
    });
    app.drain_streams();
    app.open_place(crate::navigation::Place::Projects);
}

fn row(app: &DesktopAppState, id: &str) -> ProjectRow {
    let mut rows = app.project_groups().into_iter().flat_map(|(_, rows)| rows);
    rows.find(|row| row.id == id).unwrap()
}

fn shown(app: &DesktopAppState) -> Vec<(ProjectGroup, Vec<String>)> {
    let groups = app.shown_project_groups().into_iter();
    groups
        .map(|(group, rows)| (group, rows.into_iter().map(|row| row.name).collect()))
        .collect()
}

#[test]
fn projects_are_grouped_by_what_they_make_with_the_latest_first() {
    let mut app = DesktopAppState::boot_for_test();
    let old = start(&mut app, "Coffee Catch", "", ProjectKind::Game);
    start(&mut app, "Warung Kopi", "", ProjectKind::Website);
    start(&mut app, "Latte launch", "", ProjectKind::Presentation);
    app.open_place(crate::navigation::Place::Projects);
    assert!(app.create_project("Before types"));
    let projects = &mut app.organization.overview.as_mut().unwrap().projects;
    for (age, project) in projects.iter_mut().enumerate() {
        project.project.updated_at_ms = 1_000 - age as u64;
        for plan in &mut project.plans {
            plan.updated_at_ms = 0;
        }
        if project.project.id == old {
            project.project.updated_at_ms = 9_000;
        }
    }

    let all = [
        (ProjectGroup::Code, vec!["Coffee Catch".to_owned(), "Warung Kopi".into()]),
        (ProjectGroup::Creative, vec!["Latte launch".into()]),
        (ProjectGroup::Other, vec!["Before types".into()]),
    ];
    assert_eq!(shown(&app), all);
    app.organization.project_group = Some(ProjectGroup::Creative);
    assert_eq!(shown(&app), all[1..2]);

    // A choice that no longer fits shows everything, never an empty page.
    let projects = &mut app.organization.overview.as_mut().unwrap().projects;
    projects.retain(|p| p.project.kind.is_none_or(ProjectKind::is_code));
    assert_eq!(shown(&app).len(), 2);
}

#[test]
fn a_project_says_what_it_is_and_how_it_is_going() {
    let mut app = DesktopAppState::boot_for_test_with_replies(&["go", "# A", "ok", "# B"]);
    let id = start(&mut app, "", "Write a report about beans", ProjectKind::Document);
    assert_eq!(row(&app, &id).status, Some(ResultStatus::Working));
    assert!(row(&app, &id).about.starts_with("Document · "));

    finish(&mut app);
    let done = row(&app, &id);
    assert_eq!(done.status, None);
    assert!(done.about.starts_with("Document · Finished "), "{}", done.about);

    // Nobody answers any more, so the next work fails.
    app.open_project(&id);
    assert!(app.ask_project("Write a report about tea"));
    finish(&mut app);
    assert_eq!(row(&app, &id).status, Some(ResultStatus::Paused));
}

#[test]
fn a_finished_file_is_not_a_question_on_the_projects_page() {
    let mut app = DesktopAppState::boot_for_test_with_replies(&["go", "# A", "ok", "# B"]);
    let id = start(&mut app, "", "Write a report about beans", ProjectKind::Document);
    finish(&mut app);
    assert_eq!(app.active_page, NavPage::Organization);
    let overview = app.organization.overview.as_mut().unwrap();
    assert_eq!(overview.decisions.len(), 1);
    assert_eq!(questions(overview).count(), 0);

    let kind = DecisionKind::Tool {
        request_id: "r".into(),
        tool_name: "run_command".into(),
    };
    overview.decisions.push(PendingDecision {
        project_id: id.clone(),
        title: "Run a command".into(),
        requested_at_ms: 1,
        kind,
    });
    assert_eq!(questions(overview).count(), 1);
    assert_eq!(row(&app, &id).status, Some(ResultStatus::WaitingForYou));
}
