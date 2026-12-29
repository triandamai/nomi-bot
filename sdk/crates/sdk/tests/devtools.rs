//! Mocked replies, on a whole device. Run with `--features devtools`.
#![cfg(feature = "devtools")]

mod common;

use common::{Device, live, on_server, until};
use foundation_proto::accounts::{MeRequest, User};
use foundation_test_support::{Person, TestApp};
use serde_json::{Value, json};
use uuid::Uuid;

async fn ana(app: &TestApp) -> Person {
    Person::sign_up(app, "ana@example.com").await
}

impl Device {
    async fn devtools(&self, method: &str, request: Value) -> Value {
        let id = Uuid::now_v7().to_string();
        let engine = self.engine.as_ref().unwrap();
        engine.send(id.clone(), "devtools", method, request.to_string().into_bytes());
        let update = self.update(&id, 0).await;
        assert_eq!(update.refusal, None);
        serde_json::from_slice(&update.answer).unwrap()
    }

    async fn mock(&self, path: &str, reply: &str, error: &str) -> i64 {
        let request = json!({ "path": path, "reply": reply, "error": error, "confirmed": true });
        let saved = self.devtools("SaveMock", request).await;
        assert_eq!(saved["problem"], "");
        saved["id"].as_i64().unwrap()
    }

    async fn requests(&self, path: &str) -> Vec<Value> {
        let list = self.devtools("ListHttp", json!({})).await;
        let items = list["items"].as_array().unwrap().iter();
        items.filter(|item| item["path"] == path).cloned().collect()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_keeps_an_edit_until_the_mock_is_off() {
    let app = live().await;
    let device = Device::of(&app, &ana(&app).await).await;
    let mock = device.mock("agents/Create", "offline", "").await;

    device.create("Supplier call").await;
    until("it was tried", async || {
        !device.requests("agents/Create").await.is_empty()
    })
    .await;
    assert_eq!(device.status().await.unsent, 1);
    assert!(on_server(&app).await.is_empty());
    let request = &device.requests("agents/Create").await[0];
    assert_eq!(
        (request["mock_id"].as_i64(), &request["error"]),
        (Some(mock), &json!("offline"))
    );

    // Sent at once, not at the next retry.
    device.devtools("SetMock", json!({ "id": mock, "on": false })).await;
    device.settled().await;
    assert_eq!(on_server(&app).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mocked_conflict_becomes_a_problem() {
    let app = live().await;
    let device = Device::of(&app, &ana(&app).await).await;
    let note = device.create("Supplier call").await;
    device.settled().await;

    device.mock("agents/Update", "error", "version_conflict").await;
    let agent = device.agent(&note.name).await;
    device.retitle(&agent, "Supplier call at 9").await.unwrap();
    until("it is a problem", async || device.problems().await.len() == 1).await;
    assert_eq!(device.requests("agents/Update").await[0]["status_code"], 409);
    assert_eq!(on_server(&app).await[0].0, "Supplier call");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mocked_success_never_reaches_the_server() {
    let app = live().await;
    let device = Device::of(&app, &ana(&app).await).await;
    device.mock("agents/Create", "success", "").await;
    device.create("Supplier call").await;
    device.settled().await;
    assert!(on_server(&app).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mocked_signed_out_refreshes_and_goes_on() {
    let app = live().await;
    let device = Device::of(&app, &ana(&app).await).await;
    device.mock("agents/Create", "error", "signed_out").await;
    device.create("Supplier call").await;
    device.settled().await;
    assert_eq!(on_server(&app).await.len(), 1);
    assert_eq!(device.requests("accounts/Refresh").await.len(), 1);
    assert!(device.status().await.signed_in);
    device.call::<User>("accounts/Me", MeRequest {}).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_live_connection_can_be_watched() {
    let app = live().await;
    let device = Device::of(&app, &ana(&app).await).await;
    device.settled().await;
    let connection = async || device.devtools("ListRealtime", json!({})).await["connection"].clone();
    until("it is connected", async || connection().await["state"] == "online").await;
    let online = connection().await;
    assert!(online["address"].as_str().unwrap().contains(':'));
    assert_eq!(online["topics"].as_array().unwrap().len(), 2);
    assert!(online["renews_at_ms"].as_i64().unwrap() > online["since_ms"].as_i64().unwrap());
}
