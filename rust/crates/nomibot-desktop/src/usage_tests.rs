use super::*;
use crate::navigation::Place;
use nomibot_core::*;

fn use_one(app: &DesktopAppState, agent_id: &str, flavor: Option<AcpFlavor>) {
    let storage = &app.engine.storage;
    let mut agent = storage.get_agent(agent_id).unwrap().unwrap();
    if flavor.is_some() {
        agent.runtime_kind = AgentRuntimeKind::AcpCli;
        agent.acp_flavor = flavor;
    }
    storage.record_request(&agent, crate::profile::current_time_ms()).unwrap();
}

#[test]
fn the_page_counts_who_worked_and_what_ran_them() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_place(Place::Usage);
    assert_eq!(app.usage.report.total, 0);
    assert_eq!(app.usage.report.bars.len(), 7);
    assert!(app.usage_sources().is_empty());

    use_one(&app, "forge", Some(AcpFlavor::ClaudeCode));
    use_one(&app, "forge", Some(AcpFlavor::ClaudeCode));
    use_one(&app, "atlas", None);
    app.refresh_usage();
    assert_eq!(app.usage.report.total, 3);
    assert_eq!(app.usage.report.crew[0].name, "Forge");
    let sources = app.usage_sources();
    let rows: Vec<_> = sources.iter().map(|s| (s.name, s.count)).collect();
    assert_eq!(rows, [("Claude", 2), ("On this computer", 1)]);

    app.show_usage(UsagePeriod::Month);
    assert_eq!(app.usage.period, UsagePeriod::Month);
    assert_eq!(app.usage.report.total, 3);
    assert!(app.usage.report.bars.len() < 7);
}

#[test]
fn a_chat_shows_up_on_the_open_page() {
    let mut app = DesktopAppState::boot_for_test_with_replies(&["Hello."]);
    app.send_chat_message("Hi".into());
    app.open_place(Place::Usage);
    for _ in 0..200 {
        app.drain_streams();
        if app.usage.report.total == 1 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the chat was never counted");
}

#[test]
fn one_request_is_not_many() {
    assert_eq!(requests(0), "0 requests");
    assert_eq!(requests(1), "1 request");
    assert_eq!(requests(12), "12 requests");
}
