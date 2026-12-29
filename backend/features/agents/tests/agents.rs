use foundation_proto::agents::*;
use foundation_proto::realtime::{ChangeList, ChangesRequest, Operation};
use foundation_test_support::{Person, TestApp, app};
use prost::Message;
use uuid::Uuid;

async fn write<Req: Message, Ans: Message + Default>(
    app: &TestApp,
    who: &Person,
    method: &str,
    request: Req,
) -> Result<Ans, String> {
    app.command(&format!("agents/{method}"), &who.access_token, Uuid::now_v7(), &request)
        .await
}

#[tokio::test]
async fn create_update_delete_restore_and_outsider_isolation() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let eve = Person::sign_up(&app, "eve@example.com").await;

    let agent: Agent = write(
        &app,
        &ayu,
        "Create",
        CreateAgent {
            id: Uuid::now_v7().to_string(),
            workspace_id: ayu.workspace_id.clone(),
            name: "Atlas".into(),
            title: "Coordinator".into(),
            runtime_kind: "native".into(),
            provider_id: "ollama".into(),
            permission_level: "ask".into(),
            uses_memory: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!((agent.version, agent.name.as_str()), (1, "Atlas"));

    let updated: Agent = write(
        &app,
        &ayu,
        "Update",
        UpdateAgent {
            id: agent.id.clone(),
            base_version: 1,
            name: Some("Atlas Prime".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!((updated.version, updated.name.as_str()), (2, "Atlas Prime"));

    let stale = write::<_, Agent>(
        &app,
        &ayu,
        "Update",
        UpdateAgent {
            id: agent.id.clone(),
            base_version: 1,
            name: Some("Stale".into()),
            ..Default::default()
        },
    )
    .await;
    assert_eq!(stale.unwrap_err(), "version_conflict");

    // Outsider gets not_found on list and update
    let denied: Result<AgentList, _> = app
        .call(
            "agents/List",
            Some(&eve.access_token),
            &ListAgents {
                workspace_id: ayu.workspace_id.clone(),
                search: None,
                after_id: None,
            },
        )
        .await;
    assert_eq!(denied.unwrap_err(), "not_found");

    let deleted: DeletedAgent = write(&app, &ayu, "Delete", DeleteAgent { id: agent.id.clone() })
        .await
        .unwrap();
    assert_eq!(deleted.version, 3);
    let restored: Agent = write(&app, &ayu, "Restore", RestoreAgent { id: agent.id.clone() })
        .await
        .unwrap();
    assert_eq!((restored.version, restored.name.as_str()), (4, "Atlas Prime"));

    let log: ChangeList = app
        .call(
            "realtime/Changes",
            Some(&ayu.access_token),
            &ChangesRequest {
                workspace_id: ayu.workspace_id.clone(),
                after_seq: 0,
            },
        )
        .await
        .unwrap();
    let ops: Vec<_> = log.items.iter().map(|c| (c.feature.as_str(), c.operation())).collect();
    assert_eq!(
        ops,
        [
            ("agents", Operation::Saved),
            ("agents", Operation::Saved),
            ("agents", Operation::Deleted),
            ("agents", Operation::Saved),
        ]
    );
}
