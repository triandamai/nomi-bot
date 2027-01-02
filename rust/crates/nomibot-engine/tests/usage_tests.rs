//! Every time the crew is put to work is counted once.

mod common;

use common::Harness;
use nomibot_core::*;
use nomibot_engine::ProjectRequest;
use nomibot_storage::now_ms;

fn used(h: &Harness) -> UsageReport {
    h.engine.storage.usage(UsagePeriod::Month, now_ms()).unwrap()
}

#[tokio::test]
async fn chats_count_even_when_nobody_answers() {
    let h = Harness::new(&["Hello."]).await;
    for _ in 0..2 {
        // The second one fails, because no reply is left. The model was still asked.
        let turn = h.engine.execute_agent_turn("atlas", "atlas", "main-atlas", "Hi", vec![], vec![], None);
        let _ = turn.await;
    }
    let report = used(&h);
    assert_eq!(report.total, 2);
    assert_eq!(report.crew[0].agent_id, "atlas");
}

#[tokio::test]
async fn project_steps_and_choosing_a_type_count() {
    let h = Harness::new(&["game", "Built.", "Tested.", "Good."]).await;
    let ask = ProjectRequest {
        organization_id: h.organization_id.clone(),
        name: String::new(),
        request: "Help me convince my landlord".into(),
        kind: None,
        folder: ProjectFolder::New { parent: None },
    };
    h.engine.begin_project(ask).await.unwrap();
    assert_eq!(used(&h).crew[0].agent_id, "scout");
    assert_eq!(h.drain().await, 3);
    let report = used(&h);
    assert_eq!(report.total, 4);
    assert_eq!(report.crew.len(), 4);
}
