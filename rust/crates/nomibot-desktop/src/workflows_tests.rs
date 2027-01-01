use super::*;
use crate::navigation::Place;
use crate::state::NavPage;

fn texts(steps: &[&str]) -> Vec<String> {
    steps.iter().map(|s| (*s).to_owned()).collect()
}

/// Atlas reads, then Forge writes.
fn with_workflow(replies: &[&str], ask: bool) -> DesktopAppState {
    let mut app = DesktopAppState::boot_for_test_with_replies(replies);
    app.open_place(Place::Workflows);
    app.new_workflow();
    app.add_workflow_step();
    app.set_workflow_crew(1, "forge");
    app.flows.draft.as_mut().unwrap().ask = ask;
    assert!(app.save_workflow("Monday email", &texts(&["Read the sales file", "Write a summary"])));
    app
}

fn open(app: &DesktopAppState) -> WorkflowDetails {
    app.workflow_details().unwrap()
}

/// The engine works on its own threads. Waits until its news has reached the page.
fn wait_for(app: &mut DesktopAppState, progress: RunProgress) {
    for _ in 0..300 {
        app.drain_streams();
        if !app.flows.runs.is_empty() && open(app).progress == progress {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("still {:?}: {}", open(app).progress, open(app).last);
}

#[test]
fn a_saved_workflow_is_listed_and_open() {
    let app = with_workflow(&[], true);
    assert_eq!(app.active_page, NavPage::Workflows);
    assert!(app.flows.draft.is_none());
    let rows = app.workflow_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].name.as_str(), rows[0].about.as_str()), ("Monday email", "2 steps"));
    let flow = open(&app);
    let steps: Vec<_> = flow.steps.iter().map(|s| (s.who.as_str(), s.text.as_str())).collect();
    assert_eq!(
        steps,
        [
            ("Atlas", "Read the sales file"),
            ("You", "Say yes before the last step"),
            ("Forge", "Write a summary"),
        ]
    );
    assert_eq!(flow.last, "Never run.");
    assert_eq!(flow.progress, RunProgress::Idle);
}

#[test]
fn a_workflow_needs_a_name_and_words_for_every_step() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_place(Place::Workflows);
    app.new_workflow();
    for (name, steps) in [(" ", vec!["Read"]), ("Email", vec![" "]), ("Email", vec![])] {
        assert!(!app.save_workflow(name, &texts(&steps)));
        let draft = app.flows.draft.as_ref().unwrap();
        assert_eq!(
            draft.error.as_deref(),
            Some("Give it a name and describe each step to save.")
        );
    }
    assert!(app.workflow_rows().is_empty());
}

#[test]
fn a_workflow_runs_every_step_and_shows_the_result() {
    let mut app = with_workflow(&["Sales went up.", "Dear team, sales went up."], false);
    app.run_workflow();
    wait_for(&mut app, RunProgress::Idle);
    let flow = open(&app);
    assert!(flow.last.contains("went well"), "{}", flow.last);
    assert_eq!(flow.result.as_deref(), Some("Dear team, sales went up."));
    assert!(flow.steps.iter().all(|s| s.state.is_none()));
}

#[test]
fn the_last_step_waits_for_a_yes() {
    let mut app = with_workflow(&["Sales went up.", "Dear team."], true);
    app.run_workflow();
    wait_for(&mut app, RunProgress::Waiting);
    let flow = open(&app);
    // What is known so far helps to decide.
    assert_eq!(flow.result.as_deref(), Some("Sales went up."));
    let states: Vec<_> = flow.steps.iter().map(|s| s.state).collect();
    assert_eq!(states, [Some("Done"), Some("Waiting for you"), Some("Next")]);
    assert_eq!(app.workflow_rows()[0].status, Some("Waiting for you"));

    app.answer_workflow(true);
    wait_for(&mut app, RunProgress::Idle);
    assert_eq!(open(&app).result.as_deref(), Some("Dear team."));
}

#[test]
fn a_no_ends_the_run_without_the_last_step() {
    let mut app = with_workflow(&["Sales went up.", "Dear team."], true);
    app.run_workflow();
    wait_for(&mut app, RunProgress::Waiting);
    app.answer_workflow(false);
    wait_for(&mut app, RunProgress::Idle);
    assert!(open(&app).last.contains("You said no"), "{}", open(&app).last);
}

#[test]
fn a_running_workflow_shows_its_step_and_can_be_stopped() {
    let mut app = with_workflow(&[], false);
    let flow = open(&app);
    let run = WorkflowRunView {
        id: "r".into(),
        workflow_id: flow.id,
        status: "running".into(),
        current_node: Some("step-2".into()),
        output: None,
        started_at_ms: 1,
        finished_at_ms: None,
    };
    assert!(app.engine.storage.start_workflow_run(&run).unwrap());
    app.refresh_all();
    let flow = open(&app);
    assert_eq!(flow.progress, RunProgress::Running);
    let states: Vec<_> = flow.steps.iter().map(|s| s.state).collect();
    assert_eq!(states, [Some("Done"), Some("Working")]);
    assert_eq!(app.workflow_rows()[0].status, Some("Running"));

    app.stop_workflow();
    assert_eq!(open(&app).progress, RunProgress::Idle);
    assert!(open(&app).last.contains("You stopped"), "{}", open(&app).last);
}

#[test]
fn a_step_that_fails_says_why_and_where() {
    let mut app = with_workflow(&[], false);
    let mut run = WorkflowRunView {
        id: "r".into(),
        workflow_id: open(&app).id,
        status: "running".into(),
        current_node: Some("step-1".into()),
        output: None,
        started_at_ms: 1,
        finished_at_ms: None,
    };
    app.engine.storage.start_workflow_run(&run).unwrap();
    run.status = "failed".into();
    run.output = Some(serde_json::json!({"error": "No account is connected."}));
    app.engine.storage.update_workflow_run(&run).unwrap();
    app.refresh_all();
    let flow = open(&app);
    assert!(flow.last.ends_with("No account is connected."), "{}", flow.last);
    assert_eq!(flow.result, None);
    assert_eq!(flow.steps[0].state, Some("Did not finish"));
}

#[test]
fn a_workflow_can_be_changed_and_removed() {
    let mut app = with_workflow(&[], true);
    let id = open(&app).id;
    app.edit_workflow();
    let draft = app.flows.draft.as_ref().unwrap();
    assert!(draft.ask);
    assert_eq!(draft.name, "Monday email");
    let steps: Vec<_> = draft.steps.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(steps, ["Read the sales file", "Write a summary"]);
    app.remove_workflow_step(0);
    assert!(app.save_workflow("Tuesday email", &texts(&["Write a summary"])));
    let flow = open(&app);
    assert_eq!((flow.id, flow.name.as_str()), (id, "Tuesday email"));
    assert_eq!(flow.steps.last().unwrap().who, "Forge");
    assert_eq!(app.workflow_rows().len(), 1);

    app.flows.removing = true;
    assert!(app.close_top_layer(), "Escape keeps it");
    app.remove_workflow();
    assert!(app.workflow_rows().is_empty() && app.workflow_details().is_none());
}

#[test]
fn a_workflow_the_editor_cannot_show_is_run_but_not_edited() {
    let mut app = with_workflow(&[], false);
    let mut graph = app.workflows.as_ref().unwrap().workflows[0].clone();
    graph.nodes.last_mut().unwrap().kind = WorkflowNodeKind::Script;
    let expected_revision = Some(graph.revision);
    app.dispatch(Command::SaveWorkflow { graph, expected_revision }).unwrap();
    assert!(!open(&app).can_edit);
    app.edit_workflow();
    assert!(app.flows.draft.is_none());

    // The example can be changed.
    app.create_sample_workflow();
    assert!(open(&app).name.contains("Digest") && open(&app).can_edit);
}

#[test]
fn leaving_and_coming_back_shows_the_list() {
    let mut app = with_workflow(&[], false);
    app.edit_workflow();
    app.flows.choosing = Some(0);
    assert!(app.close_top_layer());
    assert!(app.flows.choosing.is_none() && app.flows.draft.is_some());
    // Escape does not throw away what was typed.
    assert!(!app.close_top_layer());
    app.open_place(Place::Workflows);
    assert!(app.flows.draft.is_none());
}
