use nomibot_core::{
    Command, CommandEnvelope, CommandOutcome, CommandResult, ConnectionState, CoreError,
    HostStatusSnapshot, LiveFilter, SnapshotData, SnapshotQuery, SnapshotResponse,
};
use nomibot_remote_client::{
    full_jitter_backoff_ms, normalize_host_url, to_ws_url, InMemorySecretStore, RemoteCacheStore,
    RemoteClient, SecretStore, CACHE_DB_FILENAME, META_HOST_ID, META_HOST_NAME, META_LAST_SEQ,
    SECRET_DEVICE_ID, SECRET_DEVICE_TOKEN, SECRET_HOST_URL,
};
use serde_json::json;
use tempfile::TempDir;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn sample_host_status_response(seq: u64, host_name: &str) -> SnapshotResponse {
    SnapshotResponse {
        as_of_seq: seq,
        captured_at_ms: 1_700_000_000_000 + seq,
        data: SnapshotData::HostStatus(HostStatusSnapshot {
            host_id: "host-1".to_owned(),
            host_name: host_name.to_owned(),
            listen_addr: "127.0.0.1:7420".to_owned(),
            active_pairing_code: None,
            pairing_expires_at_ms: None,
            paired_devices: Vec::new(),
            uptime_secs: 42,
            version: "0.1.0".to_owned(),
        }),
    }
}

fn sample_command(id: &str, issued_at_ms: u64) -> CommandEnvelope {
    CommandEnvelope {
        schema_version: 1,
        command_id: id.to_owned(),
        issued_at_ms,
        host_id: Some("host-1".to_owned()),
        command: Command::DeleteAgent {
            agent_id: "agent-123".to_owned(),
        },
    }
}

#[test]
fn sqlite_cache_snapshot_meta_and_clear() {
    let dir = TempDir::new().expect("tempdir");
    let store = RemoteCacheStore::open(dir.path()).expect("open cache");
    assert!(dir.path().join(CACHE_DB_FILENAME).exists());

    assert!(store.load_snapshot("overview").expect("load").is_none());
    store
        .save_snapshot("overview", r#"{"ok":true}"#, 10, 1000)
        .expect("save");
    let snap = store.load_snapshot("overview").expect("load").expect("some");
    assert_eq!(snap.query_key, "overview");
    assert_eq!(snap.payload_json, r#"{"ok":true}"#);
    assert_eq!(snap.as_of_seq, 10);
    assert_eq!(snap.updated_at_ms, 1000);

    // Upsert overwrites cleanly.
    store
        .save_snapshot("overview", r#"{"ok":2}"#, 25, 2000)
        .expect("overwrite");
    let updated = store.load_snapshot("overview").expect("load").expect("some");
    assert_eq!(updated.payload_json, r#"{"ok":2}"#);
    assert_eq!(updated.as_of_seq, 25);

    store.set_meta(META_LAST_SEQ, "25").expect("set_meta");
    store.set_meta(META_HOST_NAME, "Studio Mac").expect("set_meta");
    assert_eq!(
        store.get_meta(META_LAST_SEQ).expect("get_meta").as_deref(),
        Some("25")
    );
    assert_eq!(
        store.get_meta(META_HOST_NAME).expect("get_meta").as_deref(),
        Some("Studio Mac")
    );

    store.clear_all().expect("clear_all");
    assert!(store.load_snapshot("overview").expect("load").is_none());
    assert!(store.get_meta(META_LAST_SEQ).expect("get_meta").is_none());
}

#[test]
fn sqlite_outbox_lifecycle() {
    let store = RemoteCacheStore::open_in_memory().expect("open in-memory");
    store.enqueue_outbox("cmd-1", r#"{"id":1}"#, 100).expect("enqueue 1");
    store.enqueue_outbox("cmd-2", r#"{"id":2}"#, 200).expect("enqueue 2");
    // Duplicate id is ignored.
    store.enqueue_outbox("cmd-1", r#"{"id":999}"#, 300).expect("dup");

    let pending = store.list_pending_outbox().expect("list pending");
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0].id, "cmd-1");
    assert_eq!(pending[0].command_json, r#"{"id":1}"#);
    assert_eq!(pending[0].attempts, 0);
    assert_eq!(pending[1].id, "cmd-2");

    // Transient failure records attempts + error and keeps entry pending for replay.
    store
        .mark_outbox_failed("cmd-1", "connection reset")
        .expect("mark failed");
    let after_fail = store.list_pending_outbox().expect("list pending");
    assert_eq!(after_fail.len(), 2);
    assert_eq!(after_fail[0].id, "cmd-1");
    assert_eq!(after_fail[0].attempts, 1);
    assert_eq!(after_fail[0].last_error.as_deref(), Some("connection reset"));

    // Mark cmd-1 sent -> only cmd-2 remains pending.
    store.mark_outbox_sent("cmd-1").expect("mark sent");
    let after_sent = store.list_pending_outbox().expect("list pending");
    assert_eq!(after_sent.len(), 1);
    assert_eq!(after_sent[0].id, "cmd-2");

    let sent_entry = store
        .get_outbox_entry("cmd-1")
        .expect("get")
        .expect("exists");
    assert_eq!(sent_entry.status, "sent");
    assert!(sent_entry.last_error.is_none());

    // Permanent failure removes cmd-2 from pending list.
    store
        .mark_outbox_permanent_failure("cmd-2", "validation error")
        .expect("permanent failure");
    assert!(store.list_pending_outbox().expect("list").is_empty());
    let perm = store
        .get_outbox_entry("cmd-2")
        .expect("get")
        .expect("exists");
    assert_eq!(perm.status, "failed");
    assert_eq!(perm.attempts, 1);
    assert_eq!(perm.last_error.as_deref(), Some("validation error"));
}

#[test]
fn url_helpers_and_backoff_bounds() {
    assert_eq!(
        normalize_host_url(" https://host.example.com:7420/ ").unwrap(),
        "https://host.example.com:7420"
    );
    assert_eq!(
        to_ws_url("https://host.example.com:7420", "/v1/events/ws?after_seq=5").unwrap(),
        "wss://host.example.com:7420/v1/events/ws?after_seq=5"
    );
    assert_eq!(
        to_ws_url("http://127.0.0.1:7420/", "/v1/live/ws").unwrap(),
        "ws://127.0.0.1:7420/v1/live/ws"
    );
    assert!(normalize_host_url("ftp://bad").is_err());

    for attempt in 0..20 {
        let ms = full_jitter_backoff_ms(attempt);
        assert!((50..=30_000).contains(&ms), "backoff out of range: {ms}");
    }
}

#[tokio::test]
async fn pair_persists_secrets_and_unpair_clears_all() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/pair"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "host_id": "host-abc",
            "host_name": "Mini Server",
            "device_id": "dev-xyz",
            "token": "tok-secret-123"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let dir = TempDir::new().expect("tempdir");
    let secrets = InMemorySecretStore::new();
    let client = RemoteClient::new(dir.path(), secrets.clone()).expect("client");

    let info = client
        .pair(&format!("{}/", server.uri()), "123456", "Pixel 9", "android")
        .await
        .expect("pair");

    assert_eq!(info.host_url, server.uri());
    assert_eq!(info.host_id, "host-abc");
    assert_eq!(info.host_name, "Mini Server");
    assert_eq!(info.device_id, "dev-xyz");

    assert_eq!(secrets.read(SECRET_HOST_URL).as_deref(), Some(server.uri().as_str()));
    assert_eq!(secrets.read(SECRET_DEVICE_TOKEN).as_deref(), Some("tok-secret-123"));
    assert_eq!(secrets.read(SECRET_DEVICE_ID).as_deref(), Some("dev-xyz"));
    assert_eq!(
        client.store().get_meta(META_HOST_ID).unwrap().as_deref(),
        Some("host-abc")
    );
    assert_eq!(client.cached_host_info(), Some(info));

    client.unpair().await.expect("unpair");
    assert!(client.cached_host_info().is_none());
    assert!(secrets.read(SECRET_DEVICE_TOKEN).is_none());
    assert!(client.store().get_meta(META_HOST_ID).unwrap().is_none());
    assert_eq!(client.connection_state(), ConnectionState::Disconnected);
}

#[tokio::test]
async fn query_caches_snapshot_and_falls_back_when_offline() {
    let server = MockServer::start().await;
    let expected = sample_host_status_response(17, "Workstation");
    Mock::given(method("POST"))
        .and(path("/v1/query"))
        .and(header("authorization", "Bearer tok-live"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&expected))
        .expect(1)
        .mount(&server)
        .await;

    let dir = TempDir::new().expect("tempdir");
    let secrets = InMemorySecretStore::new();
    secrets.write(SECRET_HOST_URL, &server.uri());
    secrets.write(SECRET_DEVICE_TOKEN, "tok-live");
    secrets.write(SECRET_DEVICE_ID, "dev-1");
    let client = RemoteClient::new(dir.path(), secrets.clone()).expect("client");

    let live = client.query(SnapshotQuery::HostStatus).await.expect("query");
    assert_eq!(live, expected);
    assert_eq!(
        client.store().get_meta(META_LAST_SEQ).unwrap().as_deref(),
        Some("17")
    );

    // Point at a closed local port to simulate offline host.
    secrets.write(SECRET_HOST_URL, "http://127.0.0.1:1");
    let fallback = client
        .query(SnapshotQuery::HostStatus)
        .await
        .expect("should fall back to cached snapshot");
    assert_eq!(fallback, expected);
}

#[tokio::test]
async fn dispatch_succeeds_and_queues_on_retryable_failure_then_replays() {
    let server = MockServer::start().await;
    let outcome = CommandOutcome {
        command_id: "cmd-ok".to_owned(),
        committed_seq: 42,
        result: CommandResult::Ack,
    };
    Mock::given(method("POST"))
        .and(path("/v1/command"))
        .and(header("authorization", "Bearer tok-cmd"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&outcome))
        .expect(1)
        .mount(&server)
        .await;

    let dir = TempDir::new().expect("tempdir");
    let secrets = InMemorySecretStore::new();
    secrets.write(SECRET_HOST_URL, &server.uri());
    secrets.write(SECRET_DEVICE_TOKEN, "tok-cmd");
    secrets.write(SECRET_DEVICE_ID, "dev-1");
    let client = RemoteClient::new(dir.path(), secrets.clone()).expect("client");

    let resp = client
        .dispatch(sample_command("cmd-ok", 1000))
        .await
        .expect("dispatch");
    assert_eq!(resp, outcome);
    assert_eq!(
        client.store().get_meta(META_LAST_SEQ).unwrap().as_deref(),
        Some("42")
    );

    // Now simulate unreachable host -> dispatch enqueues into outbox.
    secrets.write(SECRET_HOST_URL, "http://127.0.0.1:1");
    let err = client
        .dispatch(sample_command("cmd-offline", 2000))
        .await
        .expect_err("should fail while offline");
    assert!(err.is_retryable());
    let pending = client.store().list_pending_outbox().expect("pending");
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, "cmd-offline");

    // Reconnect and replay outbox.
    let replay_server = MockServer::start().await;
    let replay_outcome = CommandOutcome {
        command_id: "cmd-offline".to_owned(),
        committed_seq: 43,
        result: CommandResult::Ack,
    };
    Mock::given(method("POST"))
        .and(path("/v1/command"))
        .and(header("authorization", "Bearer tok-cmd"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&replay_outcome))
        .expect(1)
        .mount(&replay_server)
        .await;

    secrets.write(SECRET_HOST_URL, &replay_server.uri());
    let replayed = client.replay_outbox().await;
    assert_eq!(replayed, 1);
    assert!(client.store().list_pending_outbox().unwrap().is_empty());
    assert_eq!(
        client.store().get_meta(META_LAST_SEQ).unwrap().as_deref(),
        Some("43")
    );
}

#[tokio::test]
async fn http_401_sets_auth_failed_state() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/query"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/command"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let dir = TempDir::new().expect("tempdir");
    let secrets = InMemorySecretStore::new();
    secrets.write(SECRET_HOST_URL, &server.uri());
    secrets.write(SECRET_DEVICE_TOKEN, "expired-token");
    secrets.write(SECRET_DEVICE_ID, "dev-1");
    let client = RemoteClient::new(dir.path(), secrets).expect("client");

    let err = client
        .query(SnapshotQuery::HostStatus)
        .await
        .expect_err("401 query must fail");
    assert!(matches!(err, CoreError::PermissionDenied { .. }));
    assert_eq!(client.connection_state(), ConnectionState::AuthFailed);

    let err = client
        .dispatch(sample_command("cmd-401", 100))
        .await
        .expect_err("401 dispatch must fail");
    assert!(matches!(err, CoreError::PermissionDenied { .. }));
    assert_eq!(client.connection_state(), ConnectionState::AuthFailed);
    // Auth failure must NOT queue into outbox.
    assert!(client.store().list_pending_outbox().unwrap().is_empty());
}

#[tokio::test]
async fn live_subscription_and_event_subscription_construct_cleanly() {
    let dir = TempDir::new().expect("tempdir");
    let secrets = InMemorySecretStore::new();
    let client = RemoteClient::new(dir.path(), secrets).expect("client");
    let mut events = client.subscribe_events(0);
    let mut live = client.subscribe_live(LiveFilter {
        conversation_id: Some("conv-1".to_owned()),
        include_logs: false,
    });

    let (ev_batch, ev_closed) = events
        .next_batch(10, std::time::Duration::from_millis(20))
        .await;
    assert!(ev_batch.is_empty());
    assert!(!ev_closed);

    let (live_batch, live_closed) = live
        .next_batch(10, std::time::Duration::from_millis(20))
        .await;
    assert!(live_batch.is_empty());
    assert!(!live_closed);
}
