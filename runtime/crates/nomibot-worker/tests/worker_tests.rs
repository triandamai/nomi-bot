use async_trait::async_trait;
use foundation_proto::runtimes::*;
use nomibot_worker::{JobExecutor, JobOutcome, WorkerConfig, WorkerRunner};
use prost::Message;
use std::sync::Arc;
use std::time::Duration;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct EchoExecutor;

#[async_trait]
impl JobExecutor for EchoExecutor {
    async fn execute(&self, job: &ExecutionJob) -> JobOutcome {
        JobOutcome {
            succeeded: true,
            reply_text: Some(format!("Echo: {}", job.prompt)),
            blocks_json: None,
            error_message: None,
            produced_file_ids: vec![],
        }
    }
}

#[tokio::test]
async fn worker_registers_claims_executes_and_completes_job_over_protobuf() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api/runtimes/RegisterWorker"))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(
                WorkerNode {
                    id: "w-1".into(),
                    workspace_id: "ws-1".into(),
                    status: "online".into(),
                    ..Default::default()
                }
                .encode_to_vec(),
            ),
        )
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api/runtimes/ClaimJob"))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(
                ClaimJobResponse {
                    job: Some(ExecutionJob {
                        id: "job-1".into(),
                        workspace_id: "ws-1".into(),
                        kind: "chat_turn".into(),
                        prompt: "hello".into(),
                        lease_generation: 2,
                        ..Default::default()
                    }),
                }
                .encode_to_vec(),
            ),
        )
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api/runtimes/CompleteJob"))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(
                ExecutionJob {
                    id: "job-1".into(),
                    status: "succeeded".into(),
                    ..Default::default()
                }
                .encode_to_vec(),
            ),
        )
        .mount(&server)
        .await;

    let runner = WorkerRunner::new(
        WorkerConfig {
            server_url: server.uri(),
            access_token: "tok".into(),
            workspace_id: "ws-1".into(),
            worker_id: "w-1".into(),
            device_id: "dev-1".into(),
            name: "Local Mac".into(),
            platform: "macos".into(),
            lease_ms: 30_000,
            poll_interval: Duration::from_secs(1),
        },
        Arc::new(EchoExecutor),
    );

    let node = runner.register(vec![]).await.unwrap();
    assert_eq!(node.status, "online");
    assert!(runner.poll_once(vec![]).await.unwrap());
}
