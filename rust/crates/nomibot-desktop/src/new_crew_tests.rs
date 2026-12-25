use super::*;

fn create(app: &mut DesktopAppState, name: &str, purpose: &str) -> bool {
    let job = app.start_new_crew(name, purpose).expect("started");
    let result = app.runtime.block_on(job).unwrap();
    app.finish_new_crew(result)
}

#[test]
fn a_described_crew_member_joins_and_says_what_they_are_built_on() {
    let mut app = DesktopAppState::boot_for_test_with_replies(&["visual-designer"]);
    app.open_new_crew();
    app.new_crew.shape = AgentShapeName::Cookie6;
    app.new_crew.tone = AgentTone::Tide;
    assert!(create(&mut app, " Pixel ", "Make my shop look lovely"));

    let agent = app.selected_agent().unwrap().agent.clone();
    assert_eq!(
        (agent.name.as_str(), agent.title.as_str()),
        ("Pixel", "Visual Designer")
    );
    assert_eq!(agent.runtime_kind, AgentRuntimeKind::Native);
    assert_eq!(
        app.selected_agent_look(),
        (AgentShapeName::Cookie6, AgentTone::Tide)
    );
    assert_eq!(app.active_page, NavPage::Chats);
    let toast = app.toast_message.clone().unwrap();
    assert!(
        toast.contains("Pixel") && toast.contains("Visual Designer"),
        "{toast}"
    );
}

#[test]
fn general_and_a_chosen_model_are_respected() {
    let mut app = DesktopAppState::boot_for_test_with_replies(&["engineer"]);
    app.open_new_crew();
    app.new_crew.base = CrewBase::General;
    app.open_new_crew_model_picker();
    let main_model = app.selected_agent().unwrap().agent.model_id.clone();
    app.apply_model_picker_selection(
        ModelPickerProvider::Cli(AcpFlavor::ClaudeCode),
        "opus",
        false,
    );
    assert!(!app.model_picker_open);
    assert_eq!(app.selected_agent().unwrap().agent.model_id, main_model);
    assert_eq!(app.new_crew_model().1, "opus");

    assert!(create(&mut app, "Claude", "Fix my code"));
    let agent = &app.selected_agent().unwrap().agent;
    assert_eq!(agent.title, "General helper");
    assert_eq!(agent.runtime_kind, AgentRuntimeKind::AcpCli);
    assert_eq!(agent.acp_flavor, Some(AcpFlavor::ClaudeCode));
    assert_eq!(agent.model_id, "opus");

    // The next form starts clean, and the picker is for the open conversation again.
    assert!(app.new_crew.model.is_none());
    app.open_model_picker();
    app.apply_model_picker_selection(ModelPickerProvider::Cli(AcpFlavor::Codex), "gpt", false);
    assert_eq!(app.selected_agent().unwrap().agent.model_id, "gpt");
}

#[test]
fn a_name_is_needed_and_a_second_press_does_nothing() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_new_crew();
    assert!(app.start_new_crew("  ", "Help").is_none());
    assert!(app.status_banner.is_some() && !app.new_crew.creating);

    let job = app.start_new_crew("Koda", "").unwrap();
    assert!(app.start_new_crew("Koda", "").is_none());
    let result = app.runtime.block_on(job).unwrap();
    assert!(app.finish_new_crew(result));
    let named = |a: &&AgentStatusSummary| a.agent.name == "Koda";
    assert_eq!(app.overview.unwrap().agents.iter().filter(named).count(), 1);
}

#[test]
fn a_problem_is_shown_and_keeps_the_form() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_new_crew();
    app.new_crew.tone = AgentTone::Ember;
    assert!(!create(&mut app, &"x".repeat(65), ""));
    assert!(app.status_banner.is_some() && !app.new_crew.creating);
    assert_eq!(app.active_page, NavPage::NewCrew);
    assert_eq!(app.new_crew.tone, AgentTone::Ember);
}

#[test]
fn finishing_does_not_pull_someone_off_another_page() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_new_crew();
    let job = app.start_new_crew("Koda", "").unwrap();
    app.open_home();
    let result = app.runtime.block_on(job).unwrap();
    assert!(app.finish_new_crew(result));
    assert_eq!(app.active_page, NavPage::Home);
    assert!(app.toast_message.is_some());
}
