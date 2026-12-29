use nomibot_core::{is_read_only_sql, mask_secrets_in_text, CoreError};
use rusqlite::{types::ValueRef, Connection};
use serde_json::{Map, Value};
use std::path::Path;

pub const MAX_TABLE_ROWS: usize = 500;
pub const MAX_TABLE_BYTES: usize = 32_000;

pub struct AgentTableSandbox;

impl AgentTableSandbox {
    fn open_agent_db(data_dir: &Path, agent_id: &str) -> Result<Connection, CoreError> {
        let safe_id: String = agent_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if safe_id.is_empty() {
            return Err(CoreError::validation(Some("agent_id"), "Invalid agent ID."));
        }
        let dir = data_dir.join("agent-tables");
        std::fs::create_dir_all(&dir).map_err(|e| {
            CoreError::runtime(format!("Could not create tables folder: {e}"), false)
        })?;
        let conn = Connection::open(dir.join(format!("{safe_id}.db"))).map_err(|e| {
            CoreError::runtime(format!("Could not open agent table store: {e}"), false)
        })?;
        conn.execute_batch("PRAGMA journal_mode = WAL;")
            .map_err(|e| CoreError::runtime(format!("Could not configure agent DB: {e}"), false))?;
        Ok(conn)
    }

    pub fn execute_write(data_dir: &Path, agent_id: &str, sql: &str) -> Result<usize, CoreError> {
        let conn = Self::open_agent_db(data_dir, agent_id)?;
        let changed = conn
            .execute(sql, [])
            .map_err(|e| CoreError::validation(Some("sql"), format!("SQL error: {e}")))?;
        Ok(changed)
    }

    pub fn list_tables(data_dir: &Path, agent_id: &str) -> Result<Vec<(String, i64)>, CoreError> {
        let conn = Self::open_agent_db(data_dir, agent_id)?;
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
            .map_err(|e| CoreError::runtime(format!("Could not inspect tables: {e}"), false))?;
        let names: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .map_err(|e| CoreError::runtime(format!("Could not read table names: {e}"), false))?
            .filter_map(Result::ok)
            .collect();

        let mut out = Vec::new();
        for name in names {
            let escaped = name.replace('"', "\"\"");
            let count: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM \"{escaped}\""), [], |r| {
                    r.get(0)
                })
                .unwrap_or(0);
            out.push((name, count));
        }
        Ok(out)
    }

    pub fn query_read_only(
        data_dir: &Path,
        agent_id: &str,
        sql: &str,
    ) -> Result<(Vec<String>, Vec<Value>, bool), CoreError> {
        if !is_read_only_sql(sql) {
            return Err(CoreError::permission_denied(
                "Only read-only SELECT, WITH, VALUES, or EXPLAIN queries are allowed.",
            ));
        }
        let conn = Self::open_agent_db(data_dir, agent_id)?;
        let mut stmt = conn
            .prepare(sql)
            .map_err(|e| CoreError::validation(Some("sql"), format!("Invalid SQL query: {e}")))?;
        let columns: Vec<String> = stmt.column_names().map(|s| s.to_string()).collect();

        let mut rows_out: Vec<Value> = Vec::new();
        let mut total_bytes: usize = 0;
        let mut truncated = false;

        let mut rows = stmt
            .query([])
            .map_err(|e| CoreError::validation(Some("sql"), format!("Query failed: {e}")))?;

        while let Some(row) = rows
            .next()
            .map_err(|e| CoreError::runtime(format!("Failed reading row: {e}"), false))?
        {
            if rows_out.len() >= MAX_TABLE_ROWS {
                truncated = true;
                break;
            }
            let mut obj = Map::new();
            for (i, col) in columns.iter().enumerate() {
                let val = match row.get_ref(i).unwrap_or(ValueRef::Null) {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => Value::from(n),
                    ValueRef::Real(f) => serde_json::Number::from_f64(f)
                        .map(Value::Number)
                        .unwrap_or(Value::Null),
                    ValueRef::Text(t) => {
                        let s = String::from_utf8_lossy(t);
                        Value::String(mask_secrets_in_text(&s))
                    }
                    ValueRef::Blob(b) => Value::String(format!("<blob {} bytes>", b.len())),
                };
                obj.insert(col.clone(), val);
            }
            let row_val = Value::Object(obj);
            let encoded_len = serde_json::to_string(&row_val)
                .map(|s| s.len())
                .unwrap_or(0);
            if total_bytes + encoded_len > MAX_TABLE_BYTES && !rows_out.is_empty() {
                truncated = true;
                break;
            }
            total_bytes += encoded_len;
            rows_out.push(row_val);
        }

        Ok((columns, rows_out, truncated))
    }
}
