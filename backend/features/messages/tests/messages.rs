use foundation_proto::approvals::*;
use foundation_proto::messages::*;
use foundation_proto::runtimes::*;
use foundation_test_support::{Person, app};
use uuid::Uuid;

#[tokio::test]
async fn dispatching_message_creates_job_and_worker_completes_with_assistant_reply() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;

    let msg: ChatMessage = app
        .command(
            "messages/Create",
            &ayu.access_token,
            Uuid::now_v7(),
            &CreateMessage {
                id: Uuid::now_v7().to_string(),
                workspace_id: ayu.workspace_id.clone(),
                conversation_id: "conv-atlas".into(),
                thread_id: "main".into(),
                role: "user".into(),
                sender_name: "Ayu".into(),
                text: "Summarize today".into(),
                dispatch: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(msg.text, "Summarize today");

    let worker_id = Uuid::now_v7().to_string();
    let worker: WorkerNode = app
        .command(
            "runtimes/RegisterWorker",
            &ayu.access_token,
            Uuid::now_v7(),
            &RegisterWorkerRequest {
                id: worker_id.clone(),
                workspace_id: ayu.workspace_id.clone(),
                device_id: "mac-1".into(),
                name: "Ayu Mac".into(),
                platform: "macos".into(),
                capabilities: vec![CliCapability {
                    flavor: "claude_code".into(),
                    available: true,
                    signed_in: true,
                    version: Some("1.0".into()),
                    models: vec!["claude-sonnet-4".into()],
                }],
            },
        )
        .await
        .unwrap();
    assert_eq!(worker.status, "online");

    let claimed: ClaimJobResponse = app
        .command(
            "runtimes/ClaimJob",
            &ayu.access_token,
            Uuid::now_v7(),
            &ClaimJobRequest {
                workspace_id: ayu.workspace_id.clone(),
                worker_id: worker_id.clone(),
                supported_flavors: vec!["claude_code".into()],
                lease_ms: 30_000,
            },
        )
        .await
        .unwrap();
    let job = claimed.job.expect("expected queued chat_turn job");
    assert_eq!(job.kind, "chat_turn");
    assert_eq!(job.lease_generation, 1);

    // Stale lease generation is rejected
    let stale = app
        .command::<_, ExecutionJob>(
            "runtimes/ReportJobProgress",
            &ayu.access_token,
            Uuid::now_v7(),
            &ReportJobProgressRequest {
                workspace_id: ayu.workspace_id.clone(),
                job_id: job.id.clone(),
                worker_id: worker_id.clone(),
                lease_generation: 0,
                draft_text: Some("bad".into()),
                ..Default::default()
            },
        )
        .await;
    assert_eq!(stale.unwrap_err(), "stale_lease");

    // Reporting an approval prompt creates an approval row
    let approval_id = Uuid::now_v7().to_string();
    let waiting: ExecutionJob = app
        .command(
            "runtimes/ReportJobProgress",
            &ayu.access_token,
            Uuid::now_v7(),
            &ReportJobProgressRequest {
                workspace_id: ayu.workspace_id.clone(),
                job_id: job.id.clone(),
                worker_id: worker_id.clone(),
                lease_generation: 1,
                approval_request: Some(ApprovalPrompt {
                    id: approval_id.clone(),
                    agent_id: "atlas".into(),
                    conversation_id: "conv-atlas".into(),
                    thread_id: "main".into(),
                    tool_name: "shell".into(),
                    summary: "Run tests".into(),
                    target_path: None,
                }),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(waiting.status, "awaiting_approval");

    let approvals: ApprovalList = app
        .call(
            "approvals/List",
            Some(&ayu.access_token),
            &ListApprovals {
                workspace_id: ayu.workspace_id.clone(),
                status: Some("pending".into()),
                conversation_id: None,
                after_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(approvals.items.len(), 1);
    assert_eq!(approvals.items[0].id, approval_id);

    // Completing the job persists the assistant reply into messages
    let done: ExecutionJob = app
        .command(
            "runtimes/CompleteJob",
            &ayu.access_token,
            Uuid::now_v7(),
            &CompleteJobRequest {
                workspace_id: ayu.workspace_id.clone(),
                job_id: job.id.clone(),
                worker_id,
                lease_generation: 1,
                succeeded: true,
                reply_text: Some("Here is your summary.".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(done.status, "succeeded");

    let messages: MessageList = app
        .call(
            "messages/List",
            Some(&ayu.access_token),
            &ListMessages {
                workspace_id: ayu.workspace_id.clone(),
                conversation_id: Some("conv-atlas".into()),
                thread_id: None,
                after_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(messages.items.len(), 2);
    assert!(
        messages
            .items
            .iter()
            .any(|m| m.role == "assistant" && m.text == "Here is your summary.")
    );
}
