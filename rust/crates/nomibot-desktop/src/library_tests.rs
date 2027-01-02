use super::*;
use crate::navigation::Place;
use crate::state::{ModelPickerProvider, NavPage};
use nomibot_core::*;

fn library() -> DesktopAppState {
    let mut app = DesktopAppState::boot_for_test();
    app.open_place(Place::Library);
    app
}

fn names(app: &DesktopAppState) -> Vec<String> {
    app.library_members().into_iter().map(|m| m.name).collect()
}

#[test]
fn everyone_is_listed_and_can_be_found_by_name_or_role() {
    let mut app = library();
    // The lead comes first, then everyone by name.
    assert_eq!(names(&app), ["Atlas", "Forge", "Scout"]);
    app.library.search = " FOR ".into();
    assert_eq!(names(&app), ["Forge"]);
    app.library.search = "research".into();
    assert_eq!(names(&app), ["Scout"]);
    app.library.search = "nobody like this".into();
    assert!(names(&app).is_empty());
    assert!(app.library_member().is_none());
}

#[test]
fn the_details_follow_the_choice_and_the_search() {
    let mut app = library();
    assert_eq!(app.library_member().unwrap().member.name, "Atlas");
    app.library.selected = Some("forge".into());
    let forge = app.library_member().unwrap();
    assert_eq!(forge.member.name, "Forge");
    assert!(forge.instructions.starts_with("You are Forge"));
    // Someone who is not in the list is not shown beside it either.
    app.library.search = "scout".into();
    assert_eq!(app.library_member().unwrap().member.name, "Scout");
    app.library.search.clear();
    assert_eq!(app.library_member().unwrap().member.name, "Forge");
}

#[test]
fn only_the_open_member_gets_the_chosen_model() {
    let mut app = library();
    let atlas = app.library_member().unwrap().runs_on;
    app.library.selected = Some("forge".into());
    assert!(app.choose_member_model());
    assert!(app.model_picker_open);
    let claude = ModelPickerProvider::Cli(AcpFlavor::ClaudeCode);
    app.apply_model_picker_selection(claude, "sonnet", false);
    let runs_on = app.library_member().unwrap().runs_on;
    assert_eq!(runs_on, format!("{} · sonnet", claude.label()));
    app.library.selected = Some("atlas".into());
    assert_eq!(app.library_member().unwrap().runs_on, atlas);
    assert_eq!(app.active_page, NavPage::Library);

    app.library.search = "nobody like this".into();
    app.model_picker_open = false;
    assert!(!app.choose_member_model());
    assert!(!app.model_picker_open);
}

#[test]
fn a_thread_starts_with_the_open_member() {
    let mut app = library();
    app.library.selected = Some("scout".into());
    app.start_member_thread();
    assert_eq!(app.active_page, NavPage::Threads);
    assert_eq!(app.selected_agent_id, "scout");
    let open = app.conversation.as_ref().unwrap();
    assert!(open.messages.is_empty());
    assert_eq!(open.thread_id, app.selected_thread_id.clone().unwrap());
    let first = app.selected_thread_id.clone();
    // An empty thread is used again instead of leaving many behind.
    app.open_place(Place::Library);
    app.start_member_thread();
    assert_eq!(app.selected_thread_id, first);
    // New threads from the list still go to the lead.
    app.start_thread();
    assert_eq!(app.selected_agent_id, "atlas");
}
