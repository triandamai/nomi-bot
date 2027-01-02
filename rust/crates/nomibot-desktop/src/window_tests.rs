//! Drives the real window with key presses.

use super::*;
use crate::organization::OrganizationTab;
use crate::state::WorkspaceHubTab;
use gpui::{MouseButton, TestAppContext, VisualTestContext};

fn open(cx: &mut TestAppContext) -> (Entity<NomiBotApp>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        apply_nomi_theme(true, None, cx);
    });
    let mut app = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| NomiBotApp::new(DesktopAppState::boot_for_test(), window, cx));
        app = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app = app.unwrap();
    cx.update(|window, cx| shortcuts::install(app.downgrade(), window.window_handle(), cx));
    cx.run_until_parked();
    (app, cx)
}

/// Types a name, then passes the setup screens.
fn open_ready(cx: &mut TestAppContext) -> (Entity<NomiBotApp>, &mut VisualTestContext) {
    let (app, cx) = open(cx);
    cx.simulate_input("Sari");
    cx.simulate_keystrokes("enter");
    app.update(cx, |app, cx| {
        assert!(app.state.profile.is_ready());
        app.state.complete_permissions_onboarding();
        app.state.skip_agent_setup();
        cx.notify();
    });
    cx.run_until_parked();
    (app, cx)
}

#[gpui::test]
fn typing_a_name_and_pressing_enter_is_the_whole_sign_up(cx: &mut TestAppContext) {
    let (app, cx) = open(cx);
    cx.simulate_keystrokes("secondary-k");
    app.update(cx, |app, cx| app.submit_name(cx));
    app.read_with(cx, |app, _| {
        assert!(!app.state.command_palette_open);
        assert!(app.state.profile.error_message.is_some());
    });
    cx.simulate_input("Sari");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        let profile = app.state.profile.profile.as_ref().unwrap();
        assert_eq!(profile.display_name, "Sari");
    });
}

#[gpui::test]
fn shortcuts_move_between_pages_without_a_click(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    for (keys, page) in [
        ("secondary-2", NavPage::Organization),
        ("secondary-3", NavPage::Chats),
        ("secondary-4", NavPage::Discover),
        ("secondary-5", NavPage::Threads),
        ("secondary-6", NavPage::Workflows),
        ("secondary-7", NavPage::Library),
        ("secondary-8", NavPage::Usage),
        ("secondary-,", NavPage::WorkspaceHub),
        ("secondary-1", NavPage::Home),
    ] {
        cx.simulate_keystrokes(keys);
        app.read_with(cx, |app, _| {
            assert_eq!(app.state.active_page, page, "{keys}")
        });
    }
}

#[gpui::test]
fn search_opens_finds_a_page_and_escape_closes_it(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    cx.simulate_keystrokes("secondary-k");
    cx.simulate_input("scout");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        assert_eq!(app.state.active_page, NavPage::Scout);
        assert!(!app.state.command_palette_open);
    });
    cx.simulate_keystrokes("secondary-k");
    app.read_with(cx, |app, _| assert!(app.state.command_palette_open));
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| assert!(!app.state.command_palette_open));
}

#[gpui::test]
fn every_page_draws_in_both_themes(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    app.update(cx, |app, _| {
        app.state.open_organization(OrganizationTab::Overview);
        assert!(app.state.create_organization("Acme"));
        assert!(app.state.create_project("Launch"));
        assert!(app.state.install_studio_crew());
        assert!(app.state.assign_work("Check the numbers"));
        let agent = app.state.selected_agent_id.clone();
        let storage = &app.state.engine.storage;
        storage
            .create_thread(&agent, "Launch film", None, None)
            .unwrap();
        app.state.open_workspace_hub(WorkspaceHubTab::Account);
    });
    for dark in [true, false] {
        for entry in navigation::find_pages("", true) {
            app.update(cx, |app, cx| {
                app.state.dark_mode = dark;
                app.state.go_to(entry.page);
                app.state.inspector_open = !dark;
                app.state.command_palette_open = dark;
                cx.notify();
            });
            cx.run_until_parked();
        }
    }
    app.update_in(cx, |app, window, cx| app.change_name(window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| assert!(app.state.profile.is_ready()));
}

#[gpui::test]
fn a_crew_member_is_made_from_what_is_typed(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    app.update_in(cx, |app, window, cx| app.open_new_crew(window, cx));
    cx.simulate_input("Koda");
    // Simulated Enter types a newline into an input that is still visible, so submit directly.
    app.update(cx, |app, cx| app.submit_new_crew(cx));
    // The engine answers from its own threads.
    for _ in 0..200 {
        cx.run_until_parked();
        if !app.read_with(cx, |app, _| app.state.new_crew.creating) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    app.read_with(cx, |app, _| {
        assert_eq!(app.state.active_page, NavPage::Chats);
        assert_eq!(app.state.selected_agent().unwrap().agent.name, "Koda");
    });
}

#[gpui::test]
fn a_project_is_made_from_what_is_typed(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    let parent = tempfile::tempdir().unwrap();
    app.update_in(cx, |app, window, cx| {
        app.open_new_project(window, cx);
        app.state.choose_project_folder(parent.path().to_path_buf());
    });
    cx.simulate_input("A small game");
    cx.simulate_keystrokes("enter");
    wait_for_project(&app, cx);
    app.read_with(cx, |app, cx| {
        assert_eq!(app.state.active_page, NavPage::Project);
        assert_eq!(app.project_input.read(cx).value(), "");
        let plan = &app.state.workspace.plans[0].plan;
        assert_eq!(plan.description, "A small game");
        assert_eq!(plan.status, nomibot_core::TaskStatus::InProgress);
    });
    assert!(parent.path().join("small-game").is_dir());
    assert!(cx.debug_bounds("chat").is_some() && cx.debug_bounds("result").is_some());
}

#[gpui::test]
fn home_starts_a_project_without_a_click(cx: &mut TestAppContext) {
    use crate::new_project::StartChoice;
    let (app, cx) = open_ready(cx);
    let parent = tempfile::tempdir().unwrap();
    app.update_in(cx, |app, window, cx| {
        app.state.choose_project_folder(parent.path().to_path_buf());
        app.new_project_name_input
            .update(cx, |input, cx| input.set_value("Bean Drop", window, cx));
        app.state.new_project.open = Some(StartChoice::Kind);
        cx.notify();
    });
    cx.run_until_parked();
    let start = cx.debug_bounds("start-box").unwrap();
    let choices = cx.debug_bounds("start-choices").unwrap();
    assert!(start.size.width > px(500.0) && start.size.height < px(240.0), "{start:?}");
    assert!(choices.origin.y >= start.origin.y + start.size.height);
    // Escape closes the choices and stays on Home.
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.state.new_project.open.is_none());
        assert_eq!(app.state.active_page, NavPage::Home);
    });

    // Nothing was clicked: the box is ready for typing.
    cx.simulate_input("A small game");
    cx.simulate_keystrokes("enter");
    wait_for_project(&app, cx);
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert_eq!(app.state.active_page, NavPage::Project);
        assert_eq!(app.state.selected_project().unwrap().project.name, "Bean Drop");
        assert_eq!(app.state.workspace.plans[0].plan.description, "A small game");
    });
    assert!(cx.debug_bounds("chat").is_some() && cx.debug_bounds("result").is_some());

    // The next request starts clean, and typing works again after coming back.
    cx.simulate_keystrokes("secondary-1");
    cx.run_until_parked();
    cx.simulate_input("Hi");
    app.read_with(cx, |app, cx| {
        assert_eq!(app.new_project_about_input.read(cx).value(), "Hi");
        assert_eq!(app.new_project_name_input.read(cx).value(), "");
    });
}

#[gpui::test]
fn a_question_goes_from_home_to_the_crew(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    let ask = cx.debug_bounds("home-question").unwrap().center();
    cx.simulate_click(ask, Default::default());
    cx.run_until_parked();
    cx.simulate_input("What time is it in Jakarta?");
    app.read_with(cx, |app, cx| {
        assert_eq!(app.state.active_page, NavPage::Chats);
        assert_eq!(app.composer.read(cx).value(), "What time is it in Jakarta?");
        assert!(app.state.organization.overview.is_none());
    });
}

#[gpui::test]
fn threads_start_find_and_open_conversations(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    app.update(cx, |app, _| app.state.send_chat_message("Hello there".into()));
    cx.simulate_keystrokes("secondary-5");
    cx.run_until_parked();
    let list = cx.debug_bounds("threads").unwrap();
    assert!(list.size.width >= px(250.0) && list.size.height > px(400.0), "{list:?}");

    let new = cx.debug_bounds("new-thread").unwrap().center();
    cx.simulate_click(new, Default::default());
    cx.run_until_parked();
    // Typing works at once, and the conversation stays beside the list.
    cx.simulate_input("Oat milk suppliers");
    app.update_in(cx, |app, window, cx| {
        assert_eq!(app.composer.read(cx).value(), "Oat milk suppliers");
        app.submit_composer(window, cx);
        assert_eq!(app.state.active_page, NavPage::Threads);
        assert_eq!(app.state.shown_threads()[0].title, "Oat milk suppliers");
        app.thread_search_input
            .update(cx, |input, cx| input.focus(window, cx));
    });
    cx.simulate_input("atl");
    cx.run_until_parked();
    app.read_with(cx, |app, _| assert_eq!(app.state.shown_threads().len(), 1));
    let row = cx.debug_bounds("thread-row").unwrap().center();
    cx.simulate_click(row, Default::default());
    app.read_with(cx, |app, _| {
        let open = app.state.conversation.as_ref().unwrap();
        assert!(open.messages.iter().any(|m| m.text == "Hello there"));
        assert_eq!(app.state.active_page, NavPage::Threads);
    });
}

#[gpui::test]
fn projects_open_with_one_click_and_the_first_needs_no_organization(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    cx.simulate_keystrokes("secondary-2");
    cx.run_until_parked();
    let make = cx.debug_bounds("first-project").unwrap().center();
    cx.simulate_click(make, Default::default());
    cx.run_until_parked();
    app.update(cx, |app, _| {
        assert_eq!(app.state.active_page, NavPage::NewProject);
        app.state.new_project.parent = None;
    });
    cx.simulate_input("A small game");
    cx.simulate_keystrokes("enter");
    wait_for_project(&app, cx);
    let id = app.read_with(cx, |app, _| app.state.organization.project_id.clone().unwrap());

    cx.simulate_keystrokes("secondary-2");
    cx.run_until_parked();
    let row = cx.debug_bounds("project-row").unwrap();
    assert!(row.size.width > px(500.0) && row.size.height < px(90.0), "{row:?}");
    // Anywhere on the row opens it, not only the button.
    cx.simulate_click(row.origin + gpui::point(px(120.0), px(20.0)), Default::default());
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert_eq!(app.state.active_page, NavPage::Project);
        assert_eq!(app.state.organization.project_id.as_ref(), Some(&id));
    });
}

fn wait_for_project(app: &Entity<NomiBotApp>, cx: &mut VisualTestContext) {
    for _ in 0..200 {
        cx.run_until_parked();
        if !app.read_with(cx, |app, _| app.state.new_project.creating) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the project was never made");
}

#[gpui::test]
fn a_request_that_cannot_start_is_kept_to_try_again(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    app.update_in(cx, |app, window, cx| {
        app.open_new_project(window, cx);
        app.state.new_project.parent = None;
    });
    cx.simulate_input("A video about coffee");
    cx.simulate_keystrokes("enter");
    wait_for_project(&app, cx);
    app.read_with(cx, |app, cx| {
        assert_eq!(app.state.active_page, NavPage::Project);
        assert_eq!(app.project_input.read(cx).value(), "A video about coffee");
        assert!(app.state.status_banner.is_some());
    });
}

#[gpui::test]
fn the_start_page_is_one_box_with_room_for_choices(cx: &mut TestAppContext) {
    use crate::new_project::{FilesFrom, StartChoice};
    let (app, cx) = open_ready(cx);
    app.update_in(cx, |app, window, cx| app.open_new_project(window, cx));
    cx.run_until_parked();
    let start = cx.debug_bounds("start-box").unwrap();
    assert!(start.size.width > px(500.0) && start.size.height < px(240.0), "{start:?}");
    for (choice, files) in [
        (StartChoice::Kind, FilesFrom::NewFolder),
        (StartChoice::Folder, FilesFrom::ExistingFolder),
        (StartChoice::Folder, FilesFrom::Repository),
    ] {
        for dark in [true, false] {
            app.update(cx, |app, cx| {
                app.state.dark_mode = dark;
                app.state.new_project.open = Some(choice);
                app.state.new_project.files = files;
                cx.notify();
            });
            cx.run_until_parked();
            let choices = cx.debug_bounds("start-choices").unwrap();
            assert!(choices.size.width > px(500.0), "{choices:?}");
            assert!(choices.origin.y >= start.origin.y + start.size.height);
        }
    }
    // Escape closes the choices before anything else.
    cx.simulate_keystrokes("escape");
    app.read_with(cx, |app, _| {
        assert!(app.state.new_project.open.is_none());
        assert_eq!(app.state.active_page, NavPage::NewProject);
    });
}

#[gpui::test]
fn an_open_project_draws_its_chat_preview_and_code(cx: &mut TestAppContext) {
    use crate::workspace::{PlanAction, ResultTab};
    let (app, cx) = open_ready(cx);
    let id = app.update_in(cx, |app, window, cx| {
        app.state.open_organization(OrganizationTab::Overview);
        assert!(app.state.create_organization("Acme"));
        assert!(app.state.create_project("Launch"));
        assert!(app.state.install_studio_crew());
        let project = app.state.selected_project().unwrap().project.clone();
        let folder = std::path::PathBuf::from(project.folder.unwrap());
        std::fs::write(folder.join("game.js"), "const a = 1;\n\tb();").unwrap();
        app.open_project(&project.id, window, cx);
        project.id
    });
    cx.simulate_input("Check the numbers");
    app.update_in(cx, |app, window, cx| app.submit_project_request(window, cx));
    cx.run_until_parked();
    let plan = app.update(cx, |app, cx| {
        assert_eq!(app.project_input.read(cx).value().as_ref(), "");
        let first = app.state.workspace.plans[0].plan.id.clone();
        assert!(app.state.act_on_plan(&first, PlanAction::Stop));
        assert!(app.state.copy_plan(&first, false));
        app.state.open_draft().unwrap().plan.id.clone()
    });
    app.update_in(cx, |app, window, cx| {
        app.plan_step_input
            .update(cx, |input, cx| input.set_value("Write it down", window, cx));
        app.submit_plan_step(window, cx);
        assert_eq!(app.state.open_draft().unwrap().steps.len(), 2);
    });
    for (tab, action) in [
        (ResultTab::Preview, None),
        (ResultTab::Files, Some(PlanAction::Start)),
        (ResultTab::Files, Some(PlanAction::Stop)),
        (ResultTab::Preview, Some(PlanAction::Continue)),
    ] {
        for dark in [true, false] {
            app.update(cx, |app, cx| {
                app.state.dark_mode = dark;
                app.state.show_result_tab(tab);
                if tab == ResultTab::Files {
                    app.state.open_project_file("game.js");
                    assert!(app.state.workspace.file.is_some());
                }
                cx.notify();
            });
            cx.run_until_parked();
        }
        if let Some(action) = action {
            app.update(cx, |app, cx| {
                assert!(app.state.act_on_plan(&plan, action));
                cx.notify();
            });
            cx.run_until_parked();
        }
    }
    app.read_with(cx, |app, _| {
        assert_eq!(app.state.organization.project_id.as_ref(), Some(&id));
        assert_eq!(app.state.active_page, NavPage::Project);
    });
}

#[cfg(unix)]
#[gpui::test]
fn a_code_project_draws_its_run_card_and_console(cx: &mut TestAppContext) {
    use nomibot_engine::RunState;
    let parent = tempfile::tempdir().unwrap();
    let (app, cx) = open_ready(cx);
    app.update_in(cx, |app, window, cx| {
        app.state.open_new_project();
        app.state.new_project.parent = Some(parent.path().to_string_lossy().into_owned());
        app.state.new_project.kind = Some(nomibot_core::ProjectKind::App);
        let job = app.state.start_new_project("Till", "").unwrap();
        let done = app.state.runtime.block_on(job).unwrap();
        assert!(app.state.finish_new_project(done));
        std::fs::write(
            parent.path().join("till/main.py"),
            "print('http://localhost:4000')\nimport time; time.sleep(60)",
        )
        .unwrap();
        let id = app.state.organization.project_id.clone().unwrap();
        app.open_project(&id, window, cx);
        assert!(app.state.run_project());
    });
    for stop in [false, true] {
        for _ in 0..200 {
            let done = app.update(cx, |app, cx| {
                app.state.poll_project_run();
                cx.notify();
                let run = app.state.workspace.run.as_ref().unwrap();
                (run.state != RunState::Running) == stop && !run.lines.is_empty()
            });
            if done {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        for dark in [true, false] {
            app.update(cx, |app, cx| {
                app.state.dark_mode = dark;
                cx.notify();
            });
            cx.run_until_parked();
        }
        app.update(cx, |app, _| {
            let run = app.state.workspace.run.as_ref().unwrap();
            assert_eq!(run.address.is_some(), !stop);
            app.state.stop_project();
        });
    }
}

#[gpui::test]
fn slides_and_videos_draw_in_the_project_preview(cx: &mut TestAppContext) {
    use nomibot_core::*;
    let (app, cx) = open_ready(cx);
    app.update_in(cx, |app, window, cx| {
        app.state.open_organization(OrganizationTab::Overview);
        assert!(app.state.create_organization("Acme"));
        assert!(app.state.create_project("Launch"));
        let id = app.state.selected_project().unwrap().project.id.clone();
        app.open_project(&id, window, cx);
    });
    let deck = slides_to_html("Deck", "# One\nHi\n- a\n> b\n```\nc\n```\n---\n## Two\n1. d");
    for (kind, media_type, content) in [
        (ArtifactKind::Presentation, "text/html", deck.as_bytes()),
        (ArtifactKind::Video, "video/mp4", b"frames".as_slice()),
    ] {
        for step in 0..2 {
            app.update(cx, |app, cx| {
                if step == 0 {
                    let project_id = app.state.organization.project_id.clone().unwrap();
                    let participant_id = app.state.owner_id();
                    app.state
                        .dispatch(Command::CreateArtifact {
                            project_id,
                            participant_id,
                            participant_kind: ParticipantKind::OrganizationMember,
                            title: "Launch".into(),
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
                    app.state.refresh_organization();
                } else {
                    app.state.turn_slide(1);
                }
                let open = app.state.organization.artifact.as_ref().unwrap();
                assert_eq!(open.artifact.kind, kind);
                assert_eq!(open.slides.len(), if open.is_playable() { 0 } else { 2 });
                app.state.dark_mode = step == 0;
                cx.notify();
            });
            cx.run_until_parked();
        }
    }
}

#[gpui::test]
fn a_page_shown_inside_the_project_draws_with_a_way_back(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    app.update_in(cx, |app, window, cx| {
        app.state.open_organization(OrganizationTab::Overview);
        assert!(app.state.create_organization("Acme"));
        assert!(app.state.create_project("Launch"));
        let id = app.state.selected_project().unwrap().project.id.clone();
        app.open_project(&id, window, cx);
        app.state.workspace.web = Some(crate::web_view::WebTarget::Page {
            folder: "/nowhere".into(),
        });
        cx.notify();
    });
    cx.run_until_parked();
    app.read_with(cx, |app, _| assert!(app.state.web_is_on_top()));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    app.read_with(cx, |app, _| assert!(app.state.workspace.web.is_none()));
}

#[gpui::test]
fn a_long_request_is_readable_and_leaves_room_for_the_plan(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    app.update_in(cx, |app, window, cx| {
        app.state.open_organization(OrganizationTab::Overview);
        assert!(app.state.create_organization("Acme"));
        assert!(app.state.create_project("Build a product"));
        assert!(app.state.install_studio_crew());
        let id = app.state.selected_project().unwrap().project.id.clone();
        app.open_project(&id, window, cx);
        assert!(app.state.ask_project(
            "A small website where a shop can make an invoice, send it, and see who has paid, with a simple list."
        ));
        cx.notify();
    });
    cx.run_until_parked();
    let request = cx.debug_bounds("request").unwrap();
    assert!(request.size.width > px(240.0), "{request:?}");
    assert!(request.size.height < px(160.0), "{request:?}");
}

/// Opens a project with a finished deck.
fn open_review(cx: &mut TestAppContext) -> (Entity<NomiBotApp>, &mut VisualTestContext) {
    let (app, cx) = open_ready(cx);
    app.update_in(cx, |app, window, cx| {
        let deck = "# Coffee\nFresh\n---\n# Price";
        app.state = DesktopAppState::boot_for_test_with_replies(&["Go", deck, "Good", deck]);
        assert!(app.state.profile.save("Sari", 1));
        app.state.complete_permissions_onboarding();
        app.state.skip_agent_setup();
        app.state.open_new_project();
        app.state.new_project.parent = None;
        app.state.new_project.kind = Some(nomibot_core::ProjectKind::Presentation);
        let job = app.state.start_new_project("Coffee", "").unwrap();
        let done = app.state.runtime.block_on(job).unwrap();
        assert!(app.state.finish_new_project(done));
        let id = app.state.organization.project_id.clone().unwrap();
        app.open_project(&id, window, cx);
        assert!(app.state.ask_project("Three slides about coffee"));
        let engine = app.state.engine.clone();
        app.state.runtime.block_on(async move {
            while engine.run_next_execution("w", 60_000).await.unwrap().is_some() {}
        });
        app.state.drain_streams();
        cx.notify();
    });
    cx.run_until_parked();
    (app, cx)
}

#[gpui::test]
fn a_finished_file_asks_nothing_and_changes_are_typed_in_the_chat(cx: &mut TestAppContext) {
    let (app, cx) = open_review(cx);
    assert!(cx.debug_bounds("decision").is_none());
    assert!(cx.debug_bounds("file-decision").is_none());

    app.update_in(cx, |app, window, cx| {
        let id = app.state.organization.artifact.as_ref().unwrap().artifact.id.clone();
        app.start_changes(&id, window, cx);
    });
    cx.run_until_parked();
    // The question gives way to the form that answers it.
    app.read_with(cx, |app, _| assert!(app.state.open_questions().is_empty()));
    cx.simulate_input("Shorter");
    app.update_in(cx, |app, window, cx| app.submit_changes(window, cx));
    cx.run_until_parked();
    app.read_with(cx, |app, cx| {
        assert_eq!(app.state.workspace.plans.len(), 2);
        assert_eq!(app.changes_input.read(cx).value(), "");
    });
}

#[gpui::test]
fn the_chat_resizes_with_the_mouse_and_the_arrow_keys(cx: &mut TestAppContext) {
    let (app, cx) = open_review(cx);
    let width = |cx: &mut VisualTestContext| cx.debug_bounds("chat").unwrap().size.width;
    assert_eq!(width(cx), px(400.0));
    let bar = cx.debug_bounds("split").unwrap().center();
    cx.simulate_mouse_down(bar, MouseButton::Left, Default::default());
    let there = bar + gpui::point(px(60.0), px(0.0));
    cx.simulate_mouse_move(there, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(there, MouseButton::Left, Default::default());
    assert_eq!(width(cx), px(460.0));
    cx.simulate_mouse_move(bar, None, Default::default());
    assert_eq!(width(cx), px(460.0));

    app.update_in(cx, |app, window, _| app.split_focus.focus(window));
    cx.simulate_keystrokes("left left");
    assert_eq!(width(cx), px(412.0));
    for _ in 0..20 {
        cx.simulate_keystrokes("left");
    }
    assert_eq!(width(cx), px(320.0));
}

#[gpui::test]
fn enter_in_the_message_box_asks_for_work(cx: &mut TestAppContext) {
    let (app, cx) = open_review(cx);
    app.update_in(cx, |app, window, cx| {
        app.project_input.update(cx, |input, cx| input.focus(window, cx));
    });
    cx.simulate_input("Add a slide");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, cx| {
        let last = app.state.workspace.plans.last().unwrap();
        assert_eq!(last.plan.description, "Add a slide");
        assert_eq!(app.project_input.read(cx).value(), "");
    });
}

#[gpui::test]
fn a_workflow_is_written_saved_and_run(cx: &mut TestAppContext) {
    fn click(cx: &mut VisualTestContext, name: &'static str) {
        let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).center();
        cx.simulate_click(at, Default::default());
        cx.run_until_parked();
    }
    let (app, cx) = open_ready(cx);
    cx.simulate_keystrokes("secondary-6");
    cx.run_until_parked();
    click(cx, "new-workflow");
    cx.simulate_input("Monday email");
    app.update_in(cx, |app, window, cx| {
        app.workflow_step_inputs[0].update(cx, |input, cx| input.focus(window, cx));
    });
    cx.simulate_input("Read the sales file");
    click(cx, "add-step");
    cx.simulate_input("Write a summary");
    click(cx, "on-a-schedule");
    click(cx, "save-workflow");
    app.read_with(cx, |app, _| {
        let flow = app.state.workflow_details().unwrap();
        assert_eq!(flow.name, "Monday email");
        assert_eq!(flow.when, "Every Monday at 08:00");
        let steps: Vec<_> = flow.steps.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(steps, ["Read the sales file", "Write a summary"]);
    });
    let card = cx.debug_bounds("workflow-card").unwrap();
    assert!(card.size.width == px(360.0) && card.size.height > px(150.0), "{card:?}");

    click(cx, "run-workflow");
    for _ in 0..200 {
        app.update(cx, |app, _| app.state.drain_streams());
        if app.read_with(cx, |app, _| !app.state.flows.runs.is_empty()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the workflow never started");
}

#[gpui::test]
fn every_place_fits_on_one_line_in_the_menu(cx: &mut TestAppContext) {
    let (_, cx) = open_ready(cx);
    let home = cx.debug_bounds("place-Home").unwrap().size.height;
    for name in ["place-Threads", "place-Studio", "place-Library", "place-Workflows", "place-Discover", "place-Usage"] {
        let height = cx.debug_bounds(name).unwrap().size.height;
        assert!(height < home + px(2.0), "{name}: {height}, not {home}");
    }
}

#[gpui::test]
fn the_library_finds_a_member_and_starts_a_thread(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    cx.simulate_keystrokes("secondary-7");
    cx.run_until_parked();
    // Typing searches at once.
    cx.simulate_input("forge");
    cx.run_until_parked();
    app.read_with(cx, |app, _| assert_eq!(app.state.library_members().len(), 1));
    let card = cx.debug_bounds("member-card").unwrap();
    assert!(card.size.width == px(340.0) && card.size.height > px(150.0), "{card:?}");

    let start = cx.debug_bounds("start-member-thread").unwrap().center();
    cx.simulate_click(start, Default::default());
    cx.run_until_parked();
    cx.simulate_input("Fix the login page");
    app.read_with(cx, |app, cx| {
        assert_eq!(app.state.active_page, NavPage::Threads);
        assert_eq!(app.state.selected_agent_id, "forge");
        assert_eq!(app.composer.read(cx).value(), "Fix the login page");
    });
}

#[gpui::test]
fn the_open_member_stays_in_view_beside_a_long_list(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    app.update(cx, |app, cx| {
        app.state.open_organization(OrganizationTab::Overview);
        assert!(app.state.create_organization("Acme"));
        assert!(app.state.create_project("Launch"));
        assert!(app.state.install_studio_crew());
        app.state.open_place(navigation::Place::Library);
        cx.notify();
    });
    cx.simulate_resize(gpui::size(px(940.0), px(620.0)));
    cx.run_until_parked();
    let before = cx.debug_bounds("member-card").unwrap();
    app.update(cx, |app, cx| {
        assert!(app.library_scroll.max_offset().height > px(100.0));
        app.library_scroll.scroll_to_bottom();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("member-card").unwrap(), before);
}

#[gpui::test]
fn one_crew_member_is_chosen_in_the_message_box(cx: &mut TestAppContext) {
    fn click(cx: &mut VisualTestContext, name: &'static str) {
        let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).center();
        cx.simulate_click(at, Default::default());
        cx.run_until_parked();
    }
    let (app, cx) = open_review(cx);
    click(cx, "ask-whom");
    click(cx, "ask-Copywriter");
    app.read_with(cx, |app, _| assert!(!app.state.workspace.choosing));
    // Typing goes on at once.
    cx.simulate_input("Why this headline?");
    cx.simulate_keystrokes("enter");
    app.read_with(cx, |app, _| {
        let last = app.state.workspace.plans.last().unwrap();
        assert_eq!(last.plan.description, "Why this headline?");
        assert_eq!(last.steps.len(), 1);
        assert_eq!(app.state.asked_member().unwrap().name, "Copywriter");
    });
}

#[gpui::test]
fn the_menu_fits_in_the_smallest_window(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    cx.simulate_resize(gpui::size(px(940.0), px(620.0)));
    // This page has one more button than the others.
    app.update(cx, |app, cx| {
        app.state.open_place(navigation::Place::Crew);
        cx.notify();
    });
    cx.run_until_parked();
    let last = cx.debug_bounds("place-Discover").unwrap();
    let search = cx.debug_bounds("menu-search").unwrap();
    let settings = cx.debug_bounds("place-Settings").unwrap();
    assert!(last.bottom() <= search.top(), "{last:?} covers {search:?}");
    assert!(settings.bottom() <= px(620.0), "{settings:?}");
}

#[gpui::test]
fn usage_changes_from_week_to_month(cx: &mut TestAppContext) {
    let (app, cx) = open_ready(cx);
    app.update(cx, |app, _| {
        let storage = &app.state.engine.storage;
        let agent = storage.get_agent("forge").unwrap().unwrap();
        storage.record_request(&agent, crate::profile::current_time_ms()).unwrap();
    });
    cx.simulate_keystrokes("secondary-8");
    cx.run_until_parked();
    let chart = cx.debug_bounds("usage-chart").unwrap();
    assert!(chart.size.width > px(300.0) && chart.size.height > px(150.0), "{chart:?}");
    let month = cx.debug_bounds("usage-month").unwrap().center();
    cx.simulate_click(month, Default::default());
    app.read_with(cx, |app, _| {
        assert_eq!(app.state.usage.period, nomibot_core::UsagePeriod::Month);
        assert_eq!(app.state.usage.report.total, 1);
    });
}
