use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use foundation_proto::agents::CreateAgent;
use foundation_proto::realtime::{Change, ChangeList};
use prost::Message;

use super::*;
use crate::store::Store;

#[test]
fn http_entries_record_lifecycle_redact_auth_and_respect_ring_limit() {
    let changes = Arc::new(AtomicUsize::new(0));
    let devtools = DevTools::new();
    let counter = changes.clone();
    devtools.set_on_change(move || {
        counter.fetch_add(1, Ordering::Relaxed);
    });

    let body = CreateAgent {
        id: "agent-1".into(),
        workspace_id: "ws-1".into(),
        name: "Buy coffee".into(),
        system_soul: "Oat latte".into(),
        pinned: true,
        ..CreateAgent::default()
    }
    .encode_to_vec();

    let id = devtools.start_http(
        "POST",
        "http://localhost:8090/api/notes/Create",
        "notes/Create",
        "cmd-1",
        vec![
            HeaderEntry::new("authorization", "Bearer super_secret_jwt_token_value_123456"),
            HeaderEntry::new("x-command-id", "cmd-1"),
        ],
        &body,
        true,
    );

    let in_flight = devtools.list_http();
    assert_eq!(in_flight.items.len(), 1);
    let entry = &in_flight.items[0];
    assert_eq!(entry.id, id);
    assert_eq!(entry.state, "in_flight");
    assert_eq!(entry.method, "POST");
    assert_eq!(entry.path, "notes/Create");
    let auth = entry
        .request_headers
        .iter()
        .find(|h| h.name == "authorization")
        .expect("auth header");
    assert!(!auth.value.contains("super_secret_jwt_token_value_123456"));
    assert!(auth.value.starts_with("Bearer "));
    assert!(entry.request_body.contains("Buy coffee"));
    assert!(entry.request_body.contains("Oat latte"));

    devtools.finish_http(
        id,
        200,
        vec![HeaderEntry::new("content-type", "application/x-protobuf")],
        &body,
        true,
        None,
    );

    let done = devtools.list_http();
    assert_eq!(done.items[0].state, "ok");
    assert_eq!(done.items[0].status_code, 200);
    assert!(done.items[0].response_body.contains("Buy coffee"));
    assert!(changes.load(Ordering::Relaxed) >= 2);

    // Ring buffer caps at MAX_ENTRIES and keeps newest first.
    for i in 0..(MAX_ENTRIES + 25) {
        let req_id = devtools.start_http(
            "GET",
            &format!("https://example.com/{i}"),
            &format!("p/{i}"),
            "",
            vec![],
            &[],
            false,
        );
        devtools.finish_http(req_id, 200, vec![], b"ok", false, None);
    }
    let capped = devtools.list_http();
    assert_eq!(capped.items.len(), MAX_ENTRIES);
    assert!(capped.items[0].id > capped.items[MAX_ENTRIES - 1].id);

    devtools.clear_http();
    assert!(devtools.list_http().items.is_empty());
}

#[test]
fn realtime_entries_record_mqtt_events_and_decode_protobuf() {
    let devtools = DevTools::new();
    let change = Change {
        seq: 42,
        feature: "notes".into(),
        entity_id: "note-9".into(),
        operation: 1,
        version: 3,
    }
    .encode_to_vec();

    devtools.record_realtime("connecting", "", "Connecting to localhost:1883", &[]);
    devtools.record_realtime("connected", "workspace/ws-1/events", "Subscribed to 2 topics", &[]);
    devtools.record_realtime("message", "workspace/ws-1/events", "notes/note-9", &change);

    let list = devtools.list_realtime();
    assert_eq!(list.items.len(), 3);
    // Newest first.
    assert_eq!(list.items[0].kind, "message");
    assert_eq!(list.items[0].topic, "workspace/ws-1/events");
    assert_eq!(list.items[0].payload_size, change.len() as i64);
    assert!(list.items[0].payload.contains("notes"));
    assert!(list.items[0].payload.contains("note-9"));
    assert_eq!(list.items[2].kind, "connecting");

    devtools.clear_realtime();
    assert!(devtools.list_realtime().items.is_empty());
}

#[test]
fn local_db_lists_tables_reads_rows_runs_sql_and_deletes() {
    let empty = list_tables(None, None).unwrap();
    assert!(!empty.has_database);
    assert!(empty.tables.is_empty());

    let dir = std::env::temp_dir().join(format!("devtools-test-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("user.db");
    let store = Store::open(&db_path).unwrap();

    store
        .write(|tx| {
            tx.execute("INSERT INTO places (workspace_id, seq) VALUES (?1, ?2)", ("ws-1", 10))?;
            tx.execute("INSERT INTO places (workspace_id, seq) VALUES (?1, ?2)", ("ws-2", 20))?;
            tx.execute(
                "INSERT INTO records (feature, id, workspace_id, version, local) VALUES (?1, ?2, ?3, ?4, ?5)",
                ("notes", "n1", "ws-1", 1, b"hello".as_slice()),
            )?;
            Ok(())
        })
        .unwrap();

    let tables = list_tables(Some(&store), Some(db_path.to_string_lossy().into_owned())).unwrap();
    assert!(tables.has_database);
    let places = tables.tables.iter().find(|t| t.name == "places").expect("places table");
    assert_eq!(places.row_count, 2);
    let records = tables
        .tables
        .iter()
        .find(|t| t.name == "records")
        .expect("records table");
    assert_eq!(records.row_count, 1);

    let rows = read_table(&store, "places", 50, 0).unwrap();
    assert_eq!(rows.columns, vec!["rowid", "workspace_id", "seq"]);
    assert_eq!(rows.rows.len(), 2);
    let first_rowid: i64 = rows.rows[0].values[0].parse().unwrap();

    // Unknown or injected table name is refused.
    let rejected = read_table(&store, "places; DROP TABLE places", 50, 0);
    assert!(rejected.is_err());

    // Custom SQL SELECT and UPDATE.
    let select = run_sql(&store, "SELECT workspace_id, seq FROM places ORDER BY seq").unwrap();
    assert!(select.error.is_empty());
    assert_eq!(select.columns, vec!["workspace_id", "seq"]);
    assert_eq!(select.rows.len(), 2);
    assert_eq!(select.rows[0].values, vec!["ws-1", "10"]);

    let update = run_sql(&store, "UPDATE places SET seq = 99 WHERE workspace_id = 'ws-1'").unwrap();
    assert!(update.error.is_empty());
    assert_eq!(update.affected_rows, 1);

    let invalid = run_sql(&store, "SELECT * FROM missing_table").unwrap();
    assert!(!invalid.error.is_empty());

    // Delete single row by rowid.
    delete_row(&store, "places", first_rowid).unwrap();
    let after_delete = read_table(&store, "places", 50, 0).unwrap();
    assert_eq!(after_delete.rows.len(), 1);

    // Clear entire table.
    clear_table(&store, "records").unwrap();
    let after_clear = read_table(&store, "records", 50, 0).unwrap();
    assert!(after_clear.rows.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

fn mock(path: &str, reply: &str) -> SaveMockRequest {
    SaveMockRequest {
        path: path.into(),
        reply: reply.into(),
        confirmed: true,
        ..SaveMockRequest::default()
    }
}

fn refusing(path: &str, error: &str) -> SaveMockRequest {
    SaveMockRequest {
        error: error.into(),
        ..mock(path, "error")
    }
}

fn reply(devtools: &DevTools, path: &str) -> Option<Reply> {
    devtools.mock_for(path, false).map(|answer| answer.reply)
}

#[test]
fn a_mock_answers_its_own_path_and_a_star_every_method() {
    let devtools = DevTools::new();
    assert!(devtools.mock_for("notes/Update", false).is_none());

    devtools.save_mock(mock("notes/*", "offline"));
    devtools.save_mock(refusing("notes/Update", "version_conflict"));

    // The exact one wins, whichever was made first.
    assert_eq!(
        reply(&devtools, "notes/Update"),
        Some(Reply::Refused(409, "version_conflict"))
    );
    assert_eq!(reply(&devtools, "notes/Create"), Some(Reply::Offline));
    assert_eq!(reply(&devtools, "notesy/Create"), None);

    let list = devtools.list_mocks();
    assert!(list.on);
    assert_eq!(list.items[0].path, "notes/Update");
    assert_eq!((list.items[0].used, list.items[1].used), (1, 1));
}

#[test]
fn mocks_can_be_switched_off_one_by_one_or_together() {
    let devtools = DevTools::new();
    let id = devtools.save_mock(mock("notes/List", "offline")).id;

    devtools.set_mock(id, false);
    assert_eq!(reply(&devtools, "notes/List"), None);
    devtools.set_mock(id, true);
    devtools.set_mocks(false);
    assert_eq!(reply(&devtools, "notes/List"), None);
    assert!(devtools.list_mocks().items[0].on, "it keeps its own switch");
    devtools.set_mocks(true);
    assert_eq!(reply(&devtools, "notes/List"), Some(Reply::Offline));

    devtools.delete_mock(id);
    assert!(devtools.list_mocks().items.is_empty());
}

#[test]
fn a_path_has_one_mock_and_saving_switches_it_on() {
    let devtools = DevTools::new();
    let first = devtools.save_mock(mock("notes/List", "offline")).id;
    devtools.set_mocks(false);
    let second = devtools.save_mock(refusing("notes/List", "limited")).id;
    assert_eq!(first, second);
    assert_eq!(reply(&devtools, "notes/List"), Some(Reply::Refused(429, "limited")));

    // Moved to another path, it no longer answers the first.
    devtools.save_mock(SaveMockRequest {
        id: first,
        ..refusing("notes/Get", "internal")
    });
    assert_eq!(reply(&devtools, "notes/List"), None);
    assert_eq!(reply(&devtools, "notes/Get"), Some(Reply::Refused(500, "internal")));
}

#[test]
fn a_mock_that_cannot_work_is_not_saved() {
    let devtools = DevTools::new();
    for path in [
        "",
        "notes",
        "notes/",
        "/List",
        "storage/files/1",
        "accounts/Refresh",
        "notes/Li st",
    ] {
        assert_eq!(devtools.save_mock(mock(path, "offline")).problem, "path", "{path}");
    }
    assert_eq!(devtools.save_mock(refusing("notes/List", "teapot")).problem, "reply");
    let broken = SaveMockRequest {
        body: "1: \"fine\"\n2: what".into(),
        ..mock("notes/List", "success")
    };
    let saved = devtools.save_mock(broken);
    assert_eq!((saved.problem, saved.line), ("body", 2));
    assert!(devtools.list_mocks().items.is_empty());
}

#[test]
fn faking_a_save_asks_first() {
    let devtools = DevTools::new();
    let unasked = |path: &str, reply: &str| SaveMockRequest {
        confirmed: false,
        ..mock(path, reply)
    };
    for path in ["notes/Update", "notes/*", "accounts/UpdateMe", "workspaces/Create"] {
        assert!(
            devtools.save_mock(unasked(path, "success")).needs_confirmation,
            "{path}"
        );
    }
    assert!(devtools.list_mocks().items.is_empty());
    assert!(!devtools.save_mock(unasked("notes/List", "success")).needs_confirmation);
    assert!(
        !devtools
            .save_mock(unasked("notes/Create", "offline"))
            .needs_confirmation
    );
}

#[test]
fn nobody_is_signed_out_by_a_mock() {
    let devtools = DevTools::new();
    devtools.save_mock(refusing("*/*", "signed_out"));
    devtools.save_mock(refusing("accounts/*", "signed_out"));
    devtools.save_mock(refusing("notes/List", "signed_out"));
    assert_eq!(reply(&devtools, "notes/List"), Some(Reply::Refused(401, "signed_out")));
    // Asked again with fresh tokens.
    assert!(devtools.mock_for("notes/List", true).is_none());
    assert!(devtools.mock_for("accounts/Refresh", false).is_none());
}

#[test]
fn a_body_survives_being_shown_and_written_back() {
    let change = Change {
        seq: 42,
        feature: "notes".into(),
        entity_id: "note-9".into(),
        operation: 1,
        version: 3,
    };
    let list = ChangeList {
        items: vec![change.clone(), change],
        latest_seq: -1,
        reload: true,
        more: false,
    };
    let note = CreateAgent {
        id: "agent-1".into(),
        name: "Say \"hi\" \\ to Zoë\n\tand 🐈".into(),
        ..CreateAgent::default()
    };
    // Raw bytes, and both fixed sizes.
    let odd = [
        &[0x0a, 0x03, 0xff, 0x00, 0xfe][..],
        &[0x15, 1, 2, 3, 4],
        &[0x19, 1, 2, 3, 4, 5, 6, 7, 8],
        &[0x22, 0],
    ]
    .concat();
    for bytes in [list.encode_to_vec(), note.encode_to_vec(), odd, vec![]] {
        let text = format_body(&bytes, true);
        assert_eq!(parse_body(&text), Ok(bytes), "{text}");
    }
    assert_eq!(parse_body("1: {\n  2: 7\n}"), Ok(vec![0x0a, 2, 0x10, 7]));
    assert_eq!(parse_body("1 {\n  2: 7\n"), Err(1));
    assert_eq!(parse_body("}"), Err(1));
    assert_eq!(parse_body("0: 1"), Err(1));
}

#[test]
fn what_belongs_to_one_change_has_a_link_in_common() {
    let devtools = DevTools::new();
    let update = foundation_proto::agents::UpdateAgent {
        id: "agent-9".into(),
        base_version: 14,
        ..Default::default()
    };
    devtools.start_http("POST", "u", "agents/Update", "", vec![], &update.encode_to_vec(), true);

    let signal = foundation_proto::realtime::Signal { seq: 42 }.encode_to_vec();
    devtools.record_realtime("message", "workspace/ws-1/events", "", &signal);

    let request = foundation_proto::realtime::ChangesRequest {
        workspace_id: "ws-1".into(),
        after_seq: 41,
    };
    let id = devtools.start_http(
        "POST",
        "u",
        "realtime/Changes",
        "",
        vec![],
        &request.encode_to_vec(),
        true,
    );
    let answer = ChangeList {
        items: vec![Change {
            seq: 42,
            feature: "agents".into(),
            entity_id: "agent-9".into(),
            version: 15,
            ..Change::default()
        }],
        latest_seq: 42,
        ..ChangeList::default()
    };
    devtools.finish_http(id, 200, vec![], &answer.encode_to_vec(), true, None);

    let http = devtools.list_http().items;
    let live = devtools.list_realtime().items;
    assert_eq!(http[1].links, ["agents/agent-9"]);
    assert_eq!(live[0].links, ["ws-1#42"]);
    assert_eq!(http[0].links, ["agents/agent-9", "ws-1#42"]);
    let changed = &http[0].changed;
    assert_eq!(changed.len(), 1);
    assert_eq!(
        (
            changed[0].feature.as_str(),
            changed[0].id.as_str(),
            changed[0].version,
            changed[0].deleted
        ),
        ("agents", "agent-9", 15, false)
    );

    devtools.start_http("POST", "u", "agents/List", "", vec![], &update.encode_to_vec(), true);
    assert!(
        devtools.list_http().items[0].links.is_empty(),
        "reading changes nothing"
    );
}

fn temporary_store() -> (Store, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("devtools-test-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    (Store::open(&dir.join("user.db")).unwrap(), dir)
}

#[test]
fn a_statement_that_changes_something_asks_first() {
    let (store, dir) = temporary_store();
    let devtools = DevTools::new();
    let changes = AtomicUsize::new(0);
    let run = |sql: &str, confirmed: bool| -> QueryResult {
        let request = serde_json::json!({ "sql": sql, "confirmed": confirmed }).to_string();
        let answer = devtools.dispatch("RunSql", request.as_bytes(), Some(&store), None, || {
            changes.fetch_add(1, Ordering::Relaxed);
        });
        serde_json::from_slice(&answer.unwrap().unwrap()).unwrap()
    };
    let insert = "INSERT INTO places VALUES ('ws-1', 1) RETURNING seq";
    assert!(run(insert, false).needs_confirmation);
    assert_eq!(run("SELECT count(*) FROM places", false).rows[0].values, ["0"]);
    assert_eq!(changes.load(Ordering::Relaxed), 0);

    let done = run(insert, true);
    assert!(!done.needs_confirmation);
    assert_eq!(changes.load(Ordering::Relaxed), 1);
    assert_eq!(run("SELECT count(*) FROM places", false).rows[0].values, ["1"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rows_come_newest_first_and_records_say_how_they_stand() {
    let (store, dir) = temporary_store();
    store
        .write(|tx| {
            for id in ["synced", "waiting", "conflict", "refused"] {
                tx.execute(
                    "INSERT INTO records (feature, id, workspace_id, version) VALUES ('notes', ?1, 'ws-1', 1)",
                    [id],
                )?;
            }
            tx.execute(
                "INSERT INTO outbox (command_id, feature, method, workspace_id, entity_id, payload)
                 VALUES ('c', 'notes', 'Update', 'ws-1', 'waiting', x'')",
                [],
            )?;
            for (id, key) in [("conflict", "version_conflict"), ("refused", "title_too_long")] {
                tx.execute(
                    "INSERT INTO problems (feature, workspace_id, entity_id, key, record, created_at_ms)
                     VALUES ('notes', 'ws-1', ?1, ?2, x'', 0)",
                    [id, key],
                )?;
            }
            Ok(())
        })
        .unwrap();
    let rows = read_table(&store, "records", 50, 0).unwrap();
    let states: Vec<&str> = rows.rows.iter().map(|row| row.state.as_str()).collect();
    assert_eq!(states, ["refused", "conflict", "waiting", "synced"]);
    assert_eq!(read_table(&store, "outbox", 50, 0).unwrap().rows[0].state, "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_long_value_with_accents_is_cut_between_letters() {
    let note = CreateAgent {
        name: "é".repeat(200),
        ..CreateAgent::default()
    };
    assert!(format_blob(&note.encode_to_vec()).ends_with('…'));
}

#[test]
fn a_stored_message_keeps_its_lines() {
    // Field 1 holds a message with "a" and 3.
    let bytes = [0x0a, 0x05, 0x0a, 0x01, b'a', 0x10, 0x03];
    assert_eq!(format_blob(&bytes), "[blob 7 B]\n1 {\n  1: \"a\"\n  2: 3\n}");
}

#[test]
fn the_live_connection_tells_how_it_is() {
    let devtools = DevTools::new();
    let now = || devtools.list_realtime().connection;
    assert_eq!(now().state, "off");

    devtools.live_connecting("localhost:1883", &["user/u-1".into(), "workspace/ws-1".into()], 5_000);
    let connecting = now();
    assert_eq!(
        (connecting.state, connecting.address.as_str()),
        ("connecting", "localhost:1883")
    );
    assert_eq!(connecting.topics, ["user/u-1", "workspace/ws-1"]);

    devtools.live_online();
    let online = now();
    assert_eq!((online.state, online.renews_at_ms), ("online", 5_000));
    assert!(online.since_ms > 0);

    devtools.live_lost("timeout", "Connection lost: Network timeout");
    devtools.live_waiting(std::time::Duration::from_secs(4));
    let waiting = now();
    assert_eq!((waiting.state, waiting.reason), ("waiting", "timeout"));
    assert!(waiting.retry_at_ms > now_ms() + 3_000);
    let list = devtools.list_realtime();
    assert_eq!(
        (list.items[0].kind.as_str(), list.items[0].reason.as_str()),
        ("error", "timeout")
    );

    devtools.live_connecting("localhost:1883", &[], 9_000);
    devtools.live_online();
    assert_eq!((now().reason, now().retry_at_ms), ("", 0));
    devtools.live_off("Signed out");
    assert_eq!(now().state, "off");
}

#[tokio::test]
async fn asking_to_retry_ends_the_wait() {
    let devtools = Arc::new(DevTools::new());
    let waiting = tokio::spawn({
        let devtools = devtools.clone();
        async move { devtools.live_wait(std::time::Duration::from_secs(60)).await }
    });
    while devtools.list_realtime().connection.state != "waiting" {
        tokio::task::yield_now().await;
    }
    devtools
        .dispatch("RetryRealtime", b"{}", None, None, || {})
        .unwrap()
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), waiting)
        .await
        .unwrap()
        .unwrap();
}
