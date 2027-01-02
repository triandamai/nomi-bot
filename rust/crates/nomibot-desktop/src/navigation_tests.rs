use super::*;
use crate::organization::{OrganizationDialog, OrganizationTab};
use crate::state::WorkspaceHubTab;

#[test]
fn notices_clear_themselves_and_warnings_stay_longer() {
    let mut app = DesktopAppState::boot_for_test();
    app.toast_message = Some("Saved".into());
    app.status_banner = Some("Could not save".into());
    assert!(!app.clear_old_notices(1_000));
    assert!(!app.clear_old_notices(1_000 + TOAST_MS - 1));
    assert!(app.clear_old_notices(1_000 + TOAST_MS));
    assert!(app.toast_message.is_none() && app.status_banner.is_some());
    assert!(app.clear_old_notices(1_000 + WARNING_MS));
    assert!(app.status_banner.is_none());
}

#[test]
fn a_new_notice_gets_its_full_time() {
    let mut app = DesktopAppState::boot_for_test();
    app.toast_message = Some("First".into());
    app.clear_old_notices(0);
    app.toast_message = Some("Second".into());
    app.clear_old_notices(TOAST_MS - 1);
    app.clear_old_notices(TOAST_MS + 1);
    assert_eq!(app.toast_message.as_deref(), Some("Second"));
}

#[test]
fn escape_closes_one_layer_at_a_time_from_the_top() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_organization(OrganizationTab::Overview);
    app.console_open = true;
    app.organization.dialog = Some(OrganizationDialog::NewOrganization);
    app.command_palette_open = true;

    assert!(app.close_top_layer());
    assert!(!app.command_palette_open && app.organization.dialog.is_some());
    assert!(app.close_top_layer());
    assert!(app.organization.dialog.is_none() && app.console_open);
    assert!(app.close_top_layer());
    assert!(!app.console_open);
    assert!(!app.close_top_layer());
}

#[test]
fn page_search_finds_pages_and_hides_demos_from_people() {
    assert_eq!(find_pages("organ", false)[0].page, NavPage::Organization);
    assert_eq!(find_pages(" SCOUT ", false)[0].page, NavPage::Scout);
    assert!(find_pages("zzz", true).is_empty());
    let demo = |p: &PageEntry| matches!(p.page, NavPage::ShowcaseSession | NavPage::DesignSystem);
    assert!(!find_pages("", false).iter().any(demo));
    assert!(find_pages("", true).iter().any(demo));
}

#[test]
fn enter_opens_the_first_page_found() {
    let mut app = DesktopAppState::boot_for_test();
    app.command_palette_open = true;
    app.command_query = "zzz".into();
    assert!(!app.open_first_found_page());
    assert!(app.command_palette_open);
    app.command_query = "organization".into();
    assert!(app.open_first_found_page());
    assert_eq!(app.active_page, NavPage::Organization);
    assert!(!app.command_palette_open);
}

#[test]
fn escape_leaves_the_name_screen_without_changing_the_name() {
    let mut app = DesktopAppState::boot_for_test();
    assert!(!app.close_top_layer(), "a name is needed first");
    assert!(app.profile.save("Sari", 1));
    app.profile.start_editing();
    assert!(!app.is_set_up());
    assert!(app.close_top_layer());
    assert!(app.profile.is_ready());
}

#[test]
fn every_page_belongs_to_one_place() {
    let mut app = DesktopAppState::boot_for_test();
    let opened: Vec<_> = Place::ALL
        .into_iter()
        .map(|place| {
            app.open_place(place);
            assert_eq!(app.active_page.place(), place);
            app.active_page
        })
        .collect();
    assert_eq!(
        opened,
        [
            NavPage::Home,
            NavPage::Threads,
            NavPage::Organization,
            NavPage::Library,
            NavPage::Workflows,
            NavPage::Chats,
            NavPage::Discover,
            NavPage::Usage,
            NavPage::WorkspaceHub,
        ]
    );
    assert_eq!(NavPage::Channels.place(), Place::Crew);
    assert_eq!(NavPage::NewCrew.place(), Place::Crew);
    assert_eq!(NavPage::NewProject.place(), Place::Studio);
    assert_eq!(NavPage::Scout.place(), Place::Settings);
    let names = Place::ALL.map(Place::label);
    assert_eq!(names, ["Home", "Threads", "Studio", "Library", "Workflows", "Crew", "Discover", "Usage", "Settings"]);
}

#[test]
fn a_settings_page_shows_its_own_tab_however_it_was_opened() {
    let mut app = DesktopAppState::boot_for_test();
    app.go_to(NavPage::Plugins);
    assert_eq!(app.settings_tab(), WorkspaceHubTab::Plugins);
    app.open_workspace_hub(WorkspaceHubTab::Host);
    assert_eq!(app.settings_tab(), WorkspaceHubTab::Host);
    app.open_place(Place::Settings);
    assert_eq!(app.settings_tab(), WorkspaceHubTab::Account);
}

#[test]
fn the_crew_list_is_shown_only_with_the_crew() {
    let mut app = DesktopAppState::boot_for_test();
    let shown = |app: &mut DesktopAppState, place| {
        app.open_place(place);
        app.crew_list_visible()
    };
    assert!(shown(&mut app, Place::Crew));
    assert!(!shown(&mut app, Place::Studio));
    app.rail_open = false;
    assert!(!shown(&mut app, Place::Crew));
}

#[test]
fn crews_can_be_discovered_before_there_is_an_organization() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_place(Place::Studio);
    assert!(app.create_organization("Acme"));
    assert!(app.create_project("Launch"));
    assert!(app.install_studio_crew());
    assert!(app.share_crew("Launch Crew").is_some());
    app.organization.dialog = Some(OrganizationDialog::RemoveOrganization);
    assert!(app.submit_organization_dialog(""));
    app.organization.catalog.clear();

    app.open_place(Place::Discover);
    assert!(app.organization.selected_id.is_none());
    assert_eq!(app.organization.catalog.len(), 1);
    let digest = app.organization.catalog[0].digest.clone();
    assert!(app.preview_catalog_crew(&digest));
    assert!(app.close_top_layer());
    assert!(app.organization.crew_preview.is_none());
}

#[test]
fn an_earlier_chat_can_be_opened_again() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_place(Place::Crew);
    let agent = app.selected_agent_id.clone();
    let id = app
        .engine
        .storage
        .create_thread(&agent, "Launch film", None, None)
        .unwrap();
    app.refresh_all();
    let threads = &app.conversation.as_ref().unwrap().threads;
    assert!(threads.iter().any(|t| t.title == "Launch film"));

    app.open_chat(&agent, Some(&id));
    assert_eq!(app.conversation.as_ref().unwrap().thread_id, id);
    app.open_chat(&agent, None);
    assert_ne!(app.conversation.as_ref().unwrap().thread_id, id);
    assert_eq!(app.active_page, NavPage::Chats);
}

#[test]
fn a_chat_from_the_old_studio_list_is_back_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    {
        let app = DesktopAppState::boot_for_test_at(dir.path());
        let message = nomibot_core::MessageView {
            id: "m1".into(),
            conversation_id: app.selected_agent_id.clone(),
            thread_id: "studio-1".into(),
            role: nomibot_core::MessageRole::User,
            sender_name: "Sari".into(),
            sender_agent_id: None,
            text: "Storyboard the launch film".into(),
            blocks: vec![],
            created_at_ms: 1,
        };
        app.engine.storage.append_message(&message).unwrap();
    }
    let mut app = DesktopAppState::boot_for_test_at(dir.path());
    let agent = app.selected_agent_id.clone();
    app.open_chat(&agent, Some("studio-1"));
    let chat = app.conversation.as_ref().unwrap();
    assert!(chat
        .threads
        .iter()
        .any(|t| t.title == "Storyboard the launch film"));
    assert_eq!(chat.messages.len(), 1);
}
