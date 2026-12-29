//! Debug-only inspection and local storage tools. Never compiled without `--features devtools`.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use foundation_proto::realtime::{Change, ChangeList, ChangesRequest, Operation, Signal};
use prost::Message;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use crate::store::Store;
use crate::{Result, SdkError, now_ms};

mod live;
mod mocks;
#[cfg(test)]
mod tests;
mod wire;

pub use live::{LiveConnection, live_reason};
#[cfg(test)]
use mocks::SaveMockRequest;
pub use mocks::{Answer, Reply};
use mocks::{DeleteMockRequest, Mocks, SetMockRequest, SetMocksRequest};
use wire::format_body;
#[cfg(test)]
use wire::parse_body;

pub const MAX_ENTRIES: usize = 500;
const CHANGES: &str = "realtime/Changes";
const MAX_SQL_ROWS: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HeaderEntry {
    pub name: String,
    pub value: String,
}

impl HeaderEntry {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HttpEntry {
    pub id: i64,
    pub timestamp_ms: i64,
    pub duration_ms: i64,
    pub method: String,
    pub url: String,
    pub path: String,
    pub command_id: String,
    pub status_code: i32,
    pub state: String,
    pub error: String,
    pub request_headers: Vec<HeaderEntry>,
    pub response_headers: Vec<HeaderEntry>,
    pub request_size: i64,
    pub response_size: i64,
    pub request_body: String,
    pub response_body: String,
    /// The mock that answered, or 0.
    pub mock_id: i64,
    /// Entries of one change have one in common: `notes/<id>`, or `<workspace>#<number>`.
    pub links: Vec<String>,
    /// The records that a sync brought.
    pub changed: Vec<ChangedRecord>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChangedRecord {
    pub feature: String,
    pub id: String,
    pub version: i64,
    pub deleted: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HttpLogList {
    pub items: Vec<HttpEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RealtimeEntry {
    pub id: i64,
    pub timestamp_ms: i64,
    pub kind: String,
    pub topic: String,
    pub summary: String,
    pub payload: String,
    pub payload_size: i64,
    /// Why it went wrong, for an `error`.
    pub reason: String,
    /// See `HttpEntry`.
    pub links: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RealtimeLogList {
    pub connection: LiveConnection,
    pub items: Vec<RealtimeEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TableInfo {
    pub name: String,
    pub row_count: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TableList {
    pub has_database: bool,
    pub path: String,
    pub tables: Vec<TableInfo>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SqlRow {
    pub values: Vec<String>,
    /// For a record: `synced`, `waiting`, `conflict` or `refused`.
    #[serde(default)]
    pub state: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<SqlRow>,
    pub affected_rows: i64,
    pub error: String,
    #[serde(default)]
    pub duration_ms: i64,
    /// It would change data and hasn't run. Send it again with `confirmed`.
    #[serde(default)]
    pub needs_confirmation: bool,
}

#[derive(Deserialize)]
struct ReadTableRequest {
    table: String,
    #[serde(default = "default_limit")]
    limit: i32,
    #[serde(default)]
    offset: i32,
}

fn default_limit() -> i32 {
    100
}

#[derive(Deserialize)]
struct RunSqlRequest {
    sql: String,
    #[serde(default)]
    confirmed: bool,
}

#[derive(Deserialize)]
struct ClearTableRequest {
    table: String,
}

#[derive(Deserialize)]
struct DeleteRowRequest {
    table: String,
    rowid: i64,
}

type ChangeCallback = Arc<dyn Fn() + Send + Sync>;

pub struct DevTools {
    next_id: AtomicI64,
    http: Mutex<VecDeque<HttpEntry>>,
    realtime: Mutex<VecDeque<RealtimeEntry>>,
    live: Mutex<LiveConnection>,
    retry: Notify,
    mocks: Mutex<Mocks>,
    on_change: Mutex<Option<ChangeCallback>>,
}

impl Default for DevTools {
    fn default() -> Self {
        Self::new()
    }
}

impl DevTools {
    pub fn new() -> Self {
        Self {
            next_id: AtomicI64::new(1),
            http: Mutex::new(VecDeque::with_capacity(64)),
            realtime: Mutex::new(VecDeque::with_capacity(64)),
            live: Mutex::default(),
            retry: Notify::new(),
            mocks: Mutex::default(),
            on_change: Mutex::new(None),
        }
    }

    pub fn set_on_change(&self, callback: impl Fn() + Send + Sync + 'static) {
        *self.on_change.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(callback));
    }

    fn new_id(&self) -> i64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    fn notify(&self) {
        let callback = self.on_change.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(callback) = callback {
            callback();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_http(
        &self,
        method: &str,
        url: &str,
        path: &str,
        command_id: &str,
        request_headers: Vec<HeaderEntry>,
        request_bytes: &[u8],
        is_protobuf: bool,
    ) -> i64 {
        let id = self.new_id();
        let entry = HttpEntry {
            id,
            timestamp_ms: now_ms(),
            duration_ms: 0,
            method: method.into(),
            url: redact_url(url),
            path: path.into(),
            command_id: command_id.into(),
            status_code: 0,
            state: "in_flight".into(),
            error: String::new(),
            request_headers: redact_headers(request_headers),
            response_headers: Vec::new(),
            request_size: request_bytes.len() as i64,
            response_size: 0,
            request_body: format_body(request_bytes, is_protobuf),
            response_body: String::new(),
            mock_id: 0,
            links: request_links(path, request_bytes),
            changed: Vec::new(),
        };
        let mut logs = self.http.lock().unwrap_or_else(PoisonError::into_inner);
        logs.push_front(entry);
        while logs.len() > MAX_ENTRIES {
            logs.pop_back();
        }
        drop(logs);
        self.notify();
        id
    }

    pub fn finish_http(
        &self,
        id: i64,
        status_code: i32,
        response_headers: Vec<HeaderEntry>,
        response_bytes: &[u8],
        is_protobuf: bool,
        error: Option<&str>,
    ) {
        let mut logs = self.http.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = logs.iter_mut().find(|item| item.id == id) {
            entry.duration_ms = (now_ms() - entry.timestamp_ms).max(0);
            entry.status_code = status_code;
            entry.response_headers = redact_headers(response_headers);
            entry.response_size = response_bytes.len() as i64;
            entry.response_body = format_body(response_bytes, is_protobuf);
            if entry.path == CHANGES && (200..300).contains(&status_code) {
                // The request only named the workspace.
                let workspace = std::mem::take(&mut entry.links);
                let list = ChangeList::decode(response_bytes).unwrap_or_default();
                entry.links = change_links(workspace.first().map_or("", String::as_str), &list);
                entry.changed = list.items.iter().map(changed_record).collect();
            }
            if let Some(err) = error {
                entry.state = "error".into();
                entry.error = err.into();
            } else if (200..300).contains(&status_code) {
                entry.state = "ok".into();
            } else {
                entry.state = "error".into();
            }
        }
        drop(logs);
        self.notify();
    }

    pub fn mark_mocked(&self, id: i64, mock_id: i64) {
        let mut logs = self.http.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = logs.iter_mut().find(|item| item.id == id) {
            entry.mock_id = mock_id;
        }
    }

    pub fn list_http(&self) -> HttpLogList {
        let logs = self.http.lock().unwrap_or_else(PoisonError::into_inner);
        HttpLogList {
            items: logs.iter().cloned().collect(),
        }
    }

    pub fn clear_http(&self) {
        self.http.lock().unwrap_or_else(PoisonError::into_inner).clear();
        self.notify();
    }

    pub fn record_realtime(&self, kind: &str, topic: &str, summary: &str, payload: &[u8]) {
        self.record(kind, topic, summary, payload, "");
    }

    fn record(&self, kind: &str, topic: &str, summary: &str, payload: &[u8], reason: &str) {
        let id = self.new_id();
        let entry = RealtimeEntry {
            id,
            timestamp_ms: now_ms(),
            kind: kind.into(),
            topic: topic.into(),
            summary: summary.into(),
            payload: format_body(payload, !payload.is_empty()),
            payload_size: payload.len() as i64,
            reason: reason.into(),
            links: signal_links(topic, payload),
        };
        let mut logs = self.realtime.lock().unwrap_or_else(PoisonError::into_inner);
        logs.push_front(entry);
        while logs.len() > MAX_ENTRIES {
            logs.pop_back();
        }
        drop(logs);
        self.notify();
    }

    pub fn list_realtime(&self) -> RealtimeLogList {
        let logs = self.realtime.lock().unwrap_or_else(PoisonError::into_inner);
        RealtimeLogList {
            connection: self.live.lock().unwrap_or_else(PoisonError::into_inner).clone(),
            items: logs.iter().cloned().collect(),
        }
    }

    pub fn clear_realtime(&self) {
        self.realtime.lock().unwrap_or_else(PoisonError::into_inner).clear();
        self.notify();
    }

    /// Dispatches a `devtools/<method>` JSON request. Returns `Some(json_bytes)` for known methods.
    pub fn dispatch(
        &self,
        method: &str,
        payload: &[u8],
        store: Option<&Store>,
        db_path: Option<String>,
        on_db_mutated: impl FnOnce(),
    ) -> Result<Option<Vec<u8>>> {
        fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>> {
            serde_json::to_vec(value).map_err(|_| SdkError::new("internal"))
        }
        fn decode<'a, T: Deserialize<'a>>(payload: &'a [u8]) -> Result<T> {
            serde_json::from_slice(payload).map_err(|_| SdkError::new("invalid_request"))
        }
        match method {
            "ListHttp" => Ok(Some(encode(&self.list_http())?)),
            "ClearHttp" => {
                self.clear_http();
                Ok(Some(b"{}".to_vec()))
            }
            "ListRealtime" => Ok(Some(encode(&self.list_realtime())?)),
            "ClearRealtime" => {
                self.clear_realtime();
                Ok(Some(b"{}".to_vec()))
            }
            "RetryRealtime" => {
                self.retry.notify_waiters();
                Ok(Some(b"{}".to_vec()))
            }
            "ListMocks" => Ok(Some(encode(&self.list_mocks())?)),
            "SaveMock" => Ok(Some(encode(&self.save_mock(decode(payload)?))?)),
            "SetMock" => {
                let req: SetMockRequest = decode(payload)?;
                self.set_mock(req.id, req.on);
                Ok(Some(b"{}".to_vec()))
            }
            "SetMocks" => {
                let req: SetMocksRequest = decode(payload)?;
                self.set_mocks(req.on);
                Ok(Some(b"{}".to_vec()))
            }
            "DeleteMock" => {
                let req: DeleteMockRequest = decode(payload)?;
                self.delete_mock(req.id);
                Ok(Some(b"{}".to_vec()))
            }
            "ListTables" => Ok(Some(encode(&list_tables(store, db_path)?)?)),
            "ReadTable" => {
                let req: ReadTableRequest = decode(payload)?;
                let store = store.ok_or_else(|| SdkError::new("signed_out"))?;
                let result = read_table(store, &req.table, req.limit, req.offset)?;
                Ok(Some(encode(&result)?))
            }
            "RunSql" => {
                let req: RunSqlRequest = decode(payload)?;
                let store = store.ok_or_else(|| SdkError::new("signed_out"))?;
                let changes = changes_data(store, &req.sql)?;
                if changes && !req.confirmed {
                    let result = QueryResult {
                        needs_confirmation: true,
                        ..QueryResult::default()
                    };
                    return Ok(Some(encode(&result)?));
                }
                let started = Instant::now();
                let mut result = run_sql(store, &req.sql)?;
                result.duration_ms = started.elapsed().as_millis() as i64;
                if changes && result.error.is_empty() {
                    on_db_mutated();
                }
                Ok(Some(encode(&result)?))
            }
            "ClearTable" => {
                let req: ClearTableRequest = decode(payload)?;
                let store = store.ok_or_else(|| SdkError::new("signed_out"))?;
                clear_table(store, &req.table)?;
                on_db_mutated();
                Ok(Some(b"{}".to_vec()))
            }
            "DeleteRow" => {
                let req: DeleteRowRequest = decode(payload)?;
                let store = store.ok_or_else(|| SdkError::new("signed_out"))?;
                delete_row(store, &req.table, req.rowid)?;
                on_db_mutated();
                Ok(Some(b"{}".to_vec()))
            }
            _ => Ok(None),
        }
    }
}

pub fn list_tables(store: Option<&Store>, path: Option<String>) -> Result<TableList> {
    let Some(store) = store else {
        return Ok(TableList {
            has_database: false,
            path: String::new(),
            tables: Vec::new(),
        });
    };
    let tables = store.read(|db| {
        let names = existing_tables(db)?;
        let mut out = Vec::with_capacity(names.len());
        for name in names {
            let quoted = quote_ident(&name);
            let count: i64 = db.query_row(&format!("SELECT COUNT(*) FROM {quoted}"), [], |row| row.get(0))?;
            out.push(TableInfo { name, row_count: count });
        }
        Ok(out)
    })?;
    Ok(TableList {
        has_database: true,
        path: path.unwrap_or_default(),
        tables,
    })
}

pub fn read_table(store: &Store, table: &str, limit: i32, offset: i32) -> Result<QueryResult> {
    let limit = limit.clamp(1, MAX_SQL_ROWS as i32);
    let offset = offset.max(0);
    store.read(|db| {
        ensure_table(db, table)?;
        let quoted = quote_ident(table);
        let sql = format!("SELECT rowid, * FROM {quoted} ORDER BY rowid DESC LIMIT ?1 OFFSET ?2");
        let mut stmt = match db.prepare(&sql) {
            Ok(stmt) => stmt,
            // WITHOUT ROWID tables have no rowid column.
            Err(_) => db.prepare(&format!("SELECT * FROM {quoted} LIMIT ?1 OFFSET ?2"))?,
        };
        let columns: Vec<String> = stmt.column_names().map(Into::into).collect();
        let count = columns.len();
        let mut rows = stmt
            .query_map(params![limit, offset], |row| read_row(row, count))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if table == "records" {
            let at = |name| columns.iter().position(|column| column == name);
            if let (Some(feature), Some(id)) = (at("feature"), at("id")) {
                for row in &mut rows {
                    row.state = record_state(db, &row.values[feature], &row.values[id])?.into();
                }
            }
        }
        Ok(QueryResult {
            columns,
            rows,
            ..QueryResult::default()
        })
    })
}

/// How the device's copy of a record stands with the server.
fn record_state(db: &Connection, feature: &str, id: &str) -> Result<&'static str> {
    if crate::store::has_unsent(db, feature, id)? {
        return Ok("waiting");
    }
    let mut stmt =
        db.prepare_cached("SELECT key FROM problems WHERE feature = ?1 AND entity_id = ?2 ORDER BY id DESC LIMIT 1")?;
    let key = stmt
        .query_map([feature, id], |row| row.get::<_, String>(0))?
        .next()
        .transpose()?;
    Ok(match key.as_deref() {
        None => "synced",
        Some("version_conflict") => "conflict",
        Some(_) => "refused",
    })
}

/// False for what can't be read as SQL: running it says what is wrong.
fn changes_data(store: &Store, sql: &str) -> Result<bool> {
    store.read(|db| Ok(db.prepare(sql.trim()).is_ok_and(|stmt| !stmt.readonly())))
}

pub fn run_sql(store: &Store, sql: &str) -> Result<QueryResult> {
    let trimmed = sql.trim();
    if trimmed.is_empty() {
        return Ok(QueryResult {
            error: "Empty SQL query".into(),
            ..QueryResult::default()
        });
    }
    store.read(|db| match db.prepare(trimmed) {
        Err(error) => Ok(QueryResult {
            error: error.to_string(),
            ..QueryResult::default()
        }),
        Ok(mut stmt) => {
            if stmt.column_count() > 0 {
                let columns: Vec<String> = stmt.column_names().map(Into::into).collect();
                let count = columns.len();
                let mut rows = Vec::new();
                match stmt.query([]) {
                    Ok(mut cursor) => {
                        while let Some(row) = cursor.next()? {
                            if rows.len() >= MAX_SQL_ROWS {
                                break;
                            }
                            rows.push(read_row(row, count)?);
                        }
                        Ok(QueryResult {
                            columns,
                            rows,
                            ..QueryResult::default()
                        })
                    }
                    Err(error) => Ok(QueryResult {
                        error: error.to_string(),
                        ..QueryResult::default()
                    }),
                }
            } else {
                match stmt.execute([]) {
                    Ok(changed) => Ok(QueryResult {
                        affected_rows: changed as i64,
                        ..QueryResult::default()
                    }),
                    Err(error) => Ok(QueryResult {
                        error: error.to_string(),
                        ..QueryResult::default()
                    }),
                }
            }
        }
    })
}

pub fn clear_table(store: &Store, table: &str) -> Result<()> {
    store.write(|tx| {
        ensure_table(tx, table)?;
        let quoted = quote_ident(table);
        tx.execute(&format!("DELETE FROM {quoted}"), [])?;
        Ok(())
    })?;
    store.scrub()
}

pub fn delete_row(store: &Store, table: &str, rowid: i64) -> Result<()> {
    store.write(|tx| {
        ensure_table(tx, table)?;
        let quoted = quote_ident(table);
        tx.execute(&format!("DELETE FROM {quoted} WHERE rowid = ?1"), [rowid])?;
        Ok(())
    })?;
    store.scrub()
}

fn existing_tables(db: &Connection) -> Result<Vec<String>> {
    let mut stmt =
        db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<String>>>()?)
}

fn ensure_table(db: &Connection, table: &str) -> Result<()> {
    if existing_tables(db)?.iter().any(|name| name == table) {
        Ok(())
    } else {
        Err(SdkError::new("not_found"))
    }
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn read_row(row: &rusqlite::Row<'_>, count: usize) -> rusqlite::Result<SqlRow> {
    let mut values = Vec::with_capacity(count);
    for idx in 0..count {
        let text = match row.get_ref(idx)? {
            ValueRef::Null => "NULL".into(),
            ValueRef::Integer(i) => i.to_string(),
            ValueRef::Real(f) => f.to_string(),
            ValueRef::Text(bytes) => String::from_utf8_lossy(bytes).into_owned(),
            ValueRef::Blob(bytes) => format_blob(bytes),
        };
        values.push(text);
    }
    Ok(SqlRow {
        values,
        state: String::new(),
    })
}

fn format_blob(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "[blob 0 B]".into();
    }
    let decoded = format_body(bytes, true);
    if decoded.chars().count() > 160 {
        let start: String = decoded.chars().take(160).collect();
        format!("[blob {} B]\n{start}…", bytes.len())
    } else {
        format!("[blob {} B]\n{}", bytes.len(), decoded.trim_end())
    }
}

/// The record that a command saves or deletes. Its id is always the first field.
fn request_links(path: &str, body: &[u8]) -> Vec<String> {
    #[derive(Message)]
    struct WithId {
        #[prost(string, tag = "1")]
        id: String,
    }
    if path == CHANGES {
        return ChangesRequest::decode(body)
            .map(|request| vec![request.workspace_id])
            .unwrap_or_default();
    }
    match (path.split_once('/'), WithId::decode(body)) {
        (Some((feature, "Create" | "Update" | "Delete" | "Restore")), Ok(record)) if !record.id.is_empty() => {
            vec![format!("{feature}/{}", record.id)]
        }
        _ => Vec::new(),
    }
}

fn signal_links(topic: &str, payload: &[u8]) -> Vec<String> {
    let mut parts = topic.split('/');
    match (parts.next(), parts.next(), Signal::decode(payload)) {
        (Some("workspace"), Some(id), Ok(signal)) if signal.seq > 0 => vec![format!("{id}#{}", signal.seq)],
        _ => Vec::new(),
    }
}

fn changed_record(change: &Change) -> ChangedRecord {
    ChangedRecord {
        feature: change.feature.clone(),
        id: change.entity_id.clone(),
        version: change.version,
        deleted: change.operation() == Operation::Deleted,
    }
}

fn change_links(workspace_id: &str, list: &ChangeList) -> Vec<String> {
    let of_change = list.items.iter().flat_map(|change| {
        [
            format!("{}/{}", change.feature, change.entity_id),
            format!("{workspace_id}#{}", change.seq),
        ]
    });
    of_change.collect()
}

fn redact_headers(headers: Vec<HeaderEntry>) -> Vec<HeaderEntry> {
    headers
        .into_iter()
        .map(|mut header| {
            let lower = header.name.to_ascii_lowercase();
            if matches!(lower.as_str(), "authorization" | "cookie" | "set-cookie") {
                header.value = redact_secret(&header.value);
            }
            header
        })
        .collect()
}

fn redact_secret(value: &str) -> String {
    if let Some((scheme, token)) = value.split_once(' ') {
        let prefix: String = token.chars().take(6).collect();
        format!("{scheme} {prefix}…")
    } else {
        let prefix: String = value.chars().take(6).collect();
        format!("{prefix}…")
    }
}

fn redact_url(url: &str) -> String {
    if let Some((base, _query)) = url.split_once('?') {
        format!("{base}?<redacted>")
    } else {
        url.into()
    }
}
