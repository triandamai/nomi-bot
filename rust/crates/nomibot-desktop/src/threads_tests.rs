use super::*;
use crate::navigation::Place;

fn say(app: &mut DesktopAppState, text: &str) {
    app.send_chat_message(text.into());
}

fn titles(app: &DesktopAppState) -> Vec<String> {
    app.shown_threads().into_iter().map(|row| row.title).collect()
}

fn ask_for_approval(app: &DesktopAppState, conversation: &str, thread: &str) {
    let storage = &app.engine.storage;
    storage
        .insert_approval(
            "a", "atlas", conversation, thread, "write_file", "Save notes.md", None, None, None, None,
        )
        .unwrap();
}

#[test]
fn a_new_thread_is_named_by_its_first_message_and_never_piles_up() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_place(Place::Threads);
    app.start_thread();
    let first = app.selected_thread_id.clone().unwrap();
    assert!(app.conversation.as_ref().unwrap().messages.is_empty());
    assert_eq!(titles(&app), [NEW_THREAD_TITLE]);
    // Pressing it again does not leave empty threads behind.
    app.start_thread();
    assert_eq!(app.selected_thread_id.as_ref(), Some(&first));

    say(&mut app, "What should I ask a supplier?");
    assert_eq!(app.active_page, NavPage::Threads);
    assert_eq!(titles(&app), ["What should I ask a supplier?"]);
    assert_eq!(app.conversation.as_ref().unwrap().thread_id, first);

    app.start_thread();
    assert_ne!(app.selected_thread_id.as_ref(), Some(&first));
    assert_eq!(titles(&app).len(), 2);
}

#[test]
fn rooms_chats_and_projects_share_one_list() {
    let mut app = DesktopAppState::boot_for_test();
    say(&mut app, "Hello Atlas");
    app.go_to(NavPage::Channels);
    let room = app.active_conversation_id();
    // Written directly, so no answer can arrive during the test.
    let message = MessageView {
        id: "m".into(),
        conversation_id: room.clone(),
        thread_id: format!("ch-{room}"),
        role: MessageRole::User,
        sender_name: "You".into(),
        sender_agent_id: None,
        text: "Hello room".into(),
        blocks: vec![],
        created_at_ms: 1,
    };
    app.engine.storage.append_message(&message).unwrap();
    app.open_organization(crate::organization::OrganizationTab::Overview);
    assert!(app.create_organization("Acme"));
    assert!(app.create_project("Launch"));
    let project = app.organization.project_id.clone().unwrap();
    assert!(app.create_organization("Other"));

    app.open_place(Place::Threads);
    let rows = app.shown_threads();
    assert_eq!(rows.len(), 3);
    let find = |wanted: &dyn Fn(&ThreadPlace) -> bool| {
        rows.iter().find(|row| wanted(&row.place)).unwrap().clone()
    };

    let in_room = find(&|p| matches!(p, ThreadPlace::Room { .. }));
    assert_eq!(in_room.last, "You: Hello room");
    app.open_thread(&in_room.place);
    assert_eq!(app.active_page, NavPage::Threads);
    assert_eq!(app.active_conversation_id(), room);
    assert!(app.is_open_thread(&in_room.place));
    say(&mut app, "Second");
    let open = app.conversation.as_ref().unwrap();
    assert!(open.messages.iter().any(|m| m.text == "Second"));

    let chat = find(&|p| matches!(p, ThreadPlace::Chat { .. }));
    app.open_thread(&chat.place);
    assert_eq!(app.active_conversation_id(), "atlas");
    assert!(app.is_open_thread(&chat.place) && !app.is_open_thread(&in_room.place));

    // A project opens on its own page, also from another organization.
    let work = find(&|p| matches!(p, ThreadPlace::Project { .. }));
    assert_eq!(work.title, "Launch");
    app.open_thread(&work.place);
    assert_eq!(app.active_page, NavPage::Project);
    assert_eq!(app.organization.project_id.as_ref(), Some(&project));
    assert_eq!(app.selected_project().unwrap().project.name, "Launch");
}

#[test]
fn threads_can_be_searched_and_limited_to_what_waits() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_place(Place::Threads);
    for text in ["Oat milk suppliers", "Rainy season menu"] {
        app.start_thread();
        say(&mut app, text);
    }
    let asking = app.selected_thread_id.clone().unwrap();
    app.threads.search = " OAT ".into();
    assert_eq!(titles(&app), ["Oat milk suppliers"]);
    app.threads.search.clear();

    app.threads.waiting_only = true;
    assert!(titles(&app).is_empty());
    ask_for_approval(&app, "atlas", &asking);
    app.refresh_threads();
    assert_eq!(titles(&app), ["Rainy season menu"]);
    assert_eq!(app.shown_threads()[0].last, "Waiting for you");
}

#[test]
fn opening_threads_shows_the_latest_conversation() {
    let mut app = DesktopAppState::boot_for_test();
    app.go_to(NavPage::Channels);
    say(&mut app, "Hello room");
    app.open_home();
    app.open_place(Place::Threads);
    let open = app.conversation.as_ref().unwrap();
    assert!(open.messages.iter().any(|m| m.text == "Hello room"));
}

#[test]
fn an_answer_is_written_only_in_the_thread_it_belongs_to() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_place(Place::Threads);
    app.start_thread();
    let open = app.selected_thread_id.clone().unwrap();
    assert!(app.is_on_screen("atlas", &open));
    assert!(!app.is_on_screen("atlas", "another"));
    assert!(!app.is_on_screen("scout", &open));
}

#[test]
fn a_quick_answer_is_not_shown_twice() {
    let mut app = DesktopAppState::boot_for_test_with_replies(&["Ask about the price."]);
    app.open_place(Place::Threads);
    app.start_thread();
    let thread = app.selected_thread_id.clone().unwrap();
    // The answer is complete before the window looks for news.
    while app.event_rx.try_recv().is_ok() || app.live_rx.try_recv().is_ok() {}
    let send = Command::SendMessage {
        target: ConversationTarget::Agent {
            agent_id: "atlas".into(),
            thread_id: Some(thread.clone()),
        },
        text: "What should I ask?".into(),
        attachments: vec![],
        skill_tags: vec![],
        context_refs: vec![],
    };
    app.dispatch(send).unwrap();
    let answered = |app: &DesktopAppState| {
        let messages = app.engine.storage.list_messages("atlas", &thread, 10).unwrap();
        messages.iter().any(|m| m.role == MessageRole::Assistant)
    };
    for _ in 0..200 {
        if answered(&app) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(answered(&app));
    std::thread::sleep(std::time::Duration::from_millis(100));
    app.drain_streams();
    assert_eq!(app.streaming_draft, "");
    assert_eq!(app.shown_threads()[0].last, "Ask about the price.");
}
