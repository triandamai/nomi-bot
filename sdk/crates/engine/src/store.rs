//! One SQLite database for each account.
//!
//! A record has two copies: `server`, as the server last sent it, and `local`, what the person
//! sees. They differ only while the record has unsent commands. A deleted record keeps its row
//! with its version and no copies, so that an older change can't bring it back.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use foundation_proto::sync::Problem;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use uuid::Uuid;

use crate::feature::{Answer, Feature, ServerRecord};
use crate::{Result, now_ms};

/// Never change one that has been released. Add another.
const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE records (
        feature TEXT NOT NULL,
        id TEXT NOT NULL,
        workspace_id TEXT NOT NULL,
        -- The server's newest version that this device knows. 0 before the server has it.
        version INTEGER NOT NULL,
        -- The newest version that someone else made. An edit based on an older one is a conflict.
        foreign_version INTEGER NOT NULL DEFAULT 0,
        server BLOB,
        local BLOB,
        PRIMARY KEY (feature, id)
    );
    CREATE INDEX records_workspace ON records (feature, workspace_id);
    CREATE TABLE outbox (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        command_id TEXT NOT NULL,
        feature TEXT NOT NULL,
        method TEXT NOT NULL,
        workspace_id TEXT NOT NULL,
        entity_id TEXT NOT NULL,
        payload BLOB NOT NULL,
        attempts INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX outbox_entity ON outbox (feature, entity_id);
    CREATE TABLE problems (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        feature TEXT NOT NULL,
        workspace_id TEXT NOT NULL,
        entity_id TEXT NOT NULL,
        key TEXT NOT NULL,
        record BLOB NOT NULL,
        created_at_ms INTEGER NOT NULL
    );
    -- How far this device has read each workspace's change log.
    CREATE TABLE places (workspace_id TEXT PRIMARY KEY, seq INTEGER NOT NULL);
    -- Answers of the server that are also useful offline.
    CREATE TABLE answers (name TEXT PRIMARY KEY, answer BLOB NOT NULL);
",
    "
    -- What this person deleted, for undoing it. Erased after 30 days, like on the server.
    CREATE TABLE deleted (
        feature TEXT NOT NULL,
        id TEXT NOT NULL,
        workspace_id TEXT NOT NULL,
        record BLOB NOT NULL,
        deleted_at_ms INTEGER NOT NULL,
        PRIMARY KEY (feature, id)
    );
    -- Commands that a deletion made unnecessary. Undoing it brings them back.
    CREATE TABLE set_aside (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        feature TEXT NOT NULL,
        method TEXT NOT NULL,
        workspace_id TEXT NOT NULL,
        entity_id TEXT NOT NULL,
        payload BLOB NOT NULL
    );
    -- What someone is still working on.
    CREATE TABLE unsaved (
        service TEXT NOT NULL,
        id TEXT NOT NULL,
        workspace_id TEXT NOT NULL,
        data BLOB NOT NULL,
        PRIMARY KEY (service, id)
    );
",
];

/// How long a deletion can be undone, here and on the server.
const KEPT_MS: i64 = 30 * 24 * 60 * 60 * 1000;

#[cfg(test)]
mod tests;

pub struct Store {
    db: Mutex<Connection>,
    /// For work that takes several steps. See `Context::in_turn`.
    pub turn: Mutex<()>,
}

pub struct RecordRow {
    pub workspace_id: String,
    pub version: i64,
    pub foreign_version: i64,
    pub local: Option<Vec<u8>>,
}

pub struct Command {
    pub id: i64,
    pub command_id: String,
    pub feature: String,
    pub method: String,
    pub workspace_id: String,
    pub entity_id: String,
    pub payload: Vec<u8>,
    pub attempts: i64,
}

fn command(row: &Row) -> rusqlite::Result<Command> {
    Ok(Command {
        id: row.get(0)?,
        command_id: row.get(1)?,
        feature: row.get(2)?,
        method: row.get(3)?,
        workspace_id: row.get(4)?,
        entity_id: row.get(5)?,
        payload: row.get(6)?,
        attempts: row.get(7)?,
    })
}

const COMMAND: &str = "SELECT id, command_id, feature, method, workspace_id, entity_id, payload, attempts FROM outbox";

pub fn path_for(folder: &Path, user_id: &str) -> PathBuf {
    folder.join(format!("{user_id}.db"))
}

/// Where an account's files are, in a folder for each workspace.
pub fn files_for(folder: &Path, user_id: &str) -> PathBuf {
    folder.join(format!("{user_id}.files"))
}

pub fn remove_files(folder: &Path) {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            tracing::error!(%error, "files couldn't be erased");
        }
        _ => {}
    }
}

pub fn remove(path: &Path) {
    for end in ["", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(end);
        let _ = std::fs::remove_file(name);
    }
}

impl Store {
    /// A damaged database is thrown away, since the server has everything it accepted.
    pub fn open(path: &Path) -> Result<Self> {
        let db = connect(path).or_else(|error| {
            use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
            if !matches!(error.sqlite_error_code(), Some(DatabaseCorrupt | NotADatabase)) {
                return Err(error);
            }
            tracing::error!(%error, "the local database is damaged, starting again");
            remove(path);
            connect(path)
        })?;
        Ok(Self {
            db: Mutex::new(db),
            turn: Mutex::default(),
        })
    }

    /// Everything in `work` happens, or nothing does.
    pub fn write<T>(&self, work: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut db = self.db.lock().unwrap_or_else(PoisonError::into_inner);
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = work(&tx)?;
        tx.commit()?;
        Ok(result)
    }

    /// Clears deleted data out of the write-ahead log too. Call it after erasing something private.
    pub fn scrub(&self) -> Result<()> {
        self.read(|db| Ok(db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?))
    }

    pub fn read<T>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        work(&self.db.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn connect(path: &Path) -> rusqlite::Result<Connection> {
    let mut db = Connection::open(path)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "NORMAL")?;
    // Overwrites what is deleted, instead of only marking its place as free.
    db.pragma_update(None, "secure_delete", "ON")?;
    let done: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    for (index, migration) in MIGRATIONS.iter().enumerate().skip(done as usize) {
        let tx = db.transaction()?;
        tx.execute_batch(migration)?;
        tx.pragma_update(None, "user_version", index as u32 + 1)?;
        tx.commit()?;
    }
    Ok(db)
}

pub fn find(db: &Connection, feature: &str, id: &str) -> Result<Option<RecordRow>> {
    let row = db.query_row(
        "SELECT workspace_id, version, foreign_version, local FROM records WHERE feature = ?1 AND id = ?2",
        [feature, id],
        |row| {
            Ok(RecordRow {
                workspace_id: row.get(0)?,
                version: row.get(1)?,
                foreign_version: row.get(2)?,
                local: row.get(3)?,
            })
        },
    );
    Ok(row.optional()?)
}

pub fn list(db: &Connection, feature: &str, workspace_id: &str) -> Result<Vec<(i64, Vec<u8>)>> {
    let mut query = db.prepare_cached(
        "SELECT version, local FROM records WHERE feature = ?1 AND workspace_id = ?2 AND local IS NOT NULL ORDER BY id",
    )?;
    let rows = query.query_map([feature, workspace_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn set_local(tx: &Transaction, feature: &str, id: &str, workspace_id: &str, local: Option<&[u8]>) -> Result<()> {
    tx.execute(
        "INSERT INTO records (feature, id, workspace_id, version, local) VALUES (?1, ?2, ?3, 0, ?4)
         ON CONFLICT (feature, id) DO UPDATE SET local = excluded.local",
        params![feature, id, workspace_id, local],
    )?;
    Ok(())
}

/// A record that only ever existed here.
pub fn forget(tx: &Transaction, feature: &str, id: &str) -> Result<()> {
    tx.execute("DELETE FROM records WHERE feature = ?1 AND id = ?2", [feature, id])?;
    tx.execute(
        "DELETE FROM outbox WHERE feature = ?1 AND entity_id = ?2",
        [feature, id],
    )?;
    Ok(())
}

pub fn has_unsent(db: &Connection, feature: &str, id: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS (SELECT 1 FROM outbox WHERE feature = ?1 AND entity_id = ?2)",
        [feature, id],
        |row| row.get(0),
    )?)
}

/// Whether the server may have heard of any unsent command for this record.
pub fn was_attempted(db: &Connection, feature: &str, id: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS (SELECT 1 FROM outbox WHERE feature = ?1 AND entity_id = ?2 AND attempts > 0)",
        [feature, id],
        |row| row.get(0),
    )?)
}

/// Takes back what was never tried. Gives the ids of those commands.
pub fn drop_unattempted(tx: &Transaction, feature: &str, id: &str) -> Result<Vec<String>> {
    let mut query = tx.prepare_cached(
        "DELETE FROM outbox WHERE feature = ?1 AND entity_id = ?2 AND attempts = 0 RETURNING command_id",
    )?;
    let ids = query.query_map([feature, id], |row| row.get(0))?;
    Ok(ids.collect::<rusqlite::Result<_>>()?)
}

/// Before a record is deleted: keeps what undoing it needs. Gives the ids of commands that don't
/// have to be sent any more.
pub fn prepare_deletion(
    tx: &Transaction,
    feature: &str,
    id: &str,
    workspace_id: &str,
    record: &[u8],
) -> Result<Vec<String>> {
    forget_old_deletions(tx)?;
    tx.execute(
        "INSERT OR REPLACE INTO deleted VALUES (?1, ?2, ?3, ?4, ?5)",
        params![feature, id, workspace_id, record, now_ms()],
    )?;
    tx.execute(
        "DELETE FROM set_aside WHERE feature = ?1 AND entity_id = ?2",
        [feature, id],
    )?;
    tx.execute(
        "INSERT INTO set_aside (feature, method, workspace_id, entity_id, payload)
         SELECT feature, method, workspace_id, entity_id, payload FROM outbox
         WHERE feature = ?1 AND entity_id = ?2 AND attempts = 0 ORDER BY id",
        [feature, id],
    )?;
    drop_unattempted(tx, feature, id)
}

/// The workspace and content of a record that was deleted on this device.
pub fn deleted(db: &Connection, feature: &str, id: &str) -> Result<Option<(String, Vec<u8>)>> {
    let row = db.query_row(
        "SELECT workspace_id, record FROM deleted WHERE feature = ?1 AND id = ?2",
        [feature, id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    );
    Ok(row.optional()?)
}

pub fn forget_deletion(tx: &Transaction, feature: &str, id: &str) -> Result<()> {
    tx.execute("DELETE FROM deleted WHERE feature = ?1 AND id = ?2", [feature, id])?;
    tx.execute(
        "DELETE FROM set_aside WHERE feature = ?1 AND entity_id = ?2",
        [feature, id],
    )?;
    Ok(())
}

/// Undoes a deletion. If the server may know of it, `restore` is the method and request that
/// brings the record back there.
pub fn undo_deletion(
    tx: &Transaction,
    feature: &str,
    id: &str,
    command_id: Uuid,
    restore: (&str, &[u8]),
) -> Result<()> {
    let Some((workspace_id, record)) = deleted(tx, feature, id)? else {
        return Ok(());
    };
    let known_to_server = find(tx, feature, id)?.is_some();
    let taken_back = !drop_unattempted(tx, feature, id)?.is_empty();
    let on_server: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM records WHERE feature = ?1 AND id = ?2 AND server IS NOT NULL)",
        [feature, id],
        |row| row.get(0),
    )?;
    set_local(tx, feature, id, &workspace_id, Some(&record))?;
    // Someone else may have deleted it as well, so taking our own back isn't always enough.
    let first_sent = version_of(tx, feature, id)? == 0;
    if known_to_server && !(taken_back && (on_server || first_sent)) {
        queue(tx, command_id, feature, restore.0, &workspace_id, id, restore.1)?;
    }
    let mut query =
        tx.prepare("DELETE FROM set_aside WHERE feature = ?1 AND entity_id = ?2 RETURNING id, method, payload")?;
    let rows = query.query_map([feature, id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    let mut commands = rows.collect::<rusqlite::Result<Vec<(i64, String, Vec<u8>)>>>()?;
    commands.sort_by_key(|command| command.0);
    for (_, method, payload) in commands {
        queue(tx, Uuid::now_v7(), feature, &method, &workspace_id, id, &payload)?;
    }
    if !has_unsent(tx, feature, id)? {
        // Others may have changed it meanwhile.
        show_server_copy(tx, feature, id)?;
    }
    forget_deletion(tx, feature, id)
}

pub fn forget_old_deletions(tx: &Transaction) -> Result<()> {
    tx.execute("DELETE FROM deleted WHERE deleted_at_ms < ?1", [now_ms() - KEPT_MS])?;
    tx.execute(
        "DELETE FROM set_aside WHERE NOT EXISTS
             (SELECT 1 FROM deleted d WHERE d.feature = set_aside.feature AND d.id = set_aside.entity_id)",
        [],
    )?;
    Ok(())
}

/// `command_id` is what the server recognises a repeated command by.
pub fn queue(
    tx: &Transaction,
    command_id: Uuid,
    feature: &str,
    method: &str,
    workspace_id: &str,
    entity_id: &str,
    payload: &[u8],
) -> Result<()> {
    tx.execute(
        "INSERT INTO outbox (command_id, feature, method, workspace_id, entity_id, payload)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            command_id.to_string(),
            feature,
            method,
            workspace_id,
            entity_id,
            payload
        ],
    )?;
    Ok(())
}

/// The requests that wait for one method, oldest first.
pub fn unsent(db: &Connection, feature: &str, method: &str) -> Result<Vec<Vec<u8>>> {
    let mut query = db.prepare_cached("SELECT payload FROM outbox WHERE feature = ?1 AND method = ?2 ORDER BY id")?;
    let rows = query.query_map([feature, method], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The ids of every command that waits.
pub fn waiting(db: &Connection) -> Result<Vec<String>> {
    let mut query = db.prepare_cached("SELECT command_id FROM outbox ORDER BY id")?;
    let rows = query.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn is_waiting(db: &Connection, command_id: &str) -> Result<bool> {
    let query = "SELECT EXISTS (SELECT 1 FROM outbox WHERE command_id = ?1)";
    Ok(db.query_row(query, [command_id], |row| row.get(0))?)
}

pub fn remove_command(tx: &Transaction, id: i64) -> Result<()> {
    tx.execute("DELETE FROM outbox WHERE id = ?1", [id])?;
    Ok(())
}

/// The next command to send. Counts the attempt first: from now on the server may know it.
pub fn take_next(tx: &Transaction) -> Result<Option<Command>> {
    let next = tx
        .query_row(&format!("{COMMAND} ORDER BY id LIMIT 1"), [], command)
        .optional()?;
    if let Some(next) = &next {
        tx.execute("UPDATE outbox SET attempts = attempts + 1 WHERE id = ?1", [next.id])?;
    }
    Ok(next)
}

/// The server ran the command.
pub fn accept(tx: &Transaction, sent: &Command, answer: Answer, feature: &dyn Feature) -> Result<()> {
    remove_command(tx, sent.id)?;
    let (version, data) = match answer {
        Answer::Saved(record) => (record.version, Some(record.data)),
        Answer::Deleted { version } => (version, None),
    };
    // If this version came in through the change log first, it looked like someone else's.
    tx.execute(
        "UPDATE records SET foreign_version = ?3 - 1 WHERE feature = ?1 AND id = ?2 AND foreign_version = ?3",
        params![sent.feature, sent.entity_id, version],
    )?;
    tx.execute(
        "UPDATE records SET version = ?3, server = ?4 WHERE feature = ?1 AND id = ?2 AND version <= ?3",
        params![sent.feature, sent.entity_id, version, data],
    )?;
    let next = tx
        .query_row(
            &format!("{COMMAND} WHERE feature = ?1 AND entity_id = ?2 ORDER BY id LIMIT 1"),
            [&sent.feature, &sent.entity_id],
            command,
        )
        .optional()?;
    match next {
        // An edit made on top of the one that was just accepted.
        Some(next) => {
            if let Some(payload) = feature.rebase(&next.method, &next.payload, version)? {
                tx.execute(
                    "UPDATE outbox SET payload = ?2 WHERE id = ?1",
                    params![next.id, payload],
                )?;
            }
        }
        None => show_server_copy(tx, &sent.feature, &sent.entity_id)?,
    }
    Ok(())
}

fn show_server_copy(tx: &Transaction, feature: &str, id: &str) -> Result<()> {
    tx.execute(
        "UPDATE records SET local = server WHERE feature = ?1 AND id = ?2",
        [feature, id],
    )?;
    Ok(())
}

/// The server refused the command for good. Later commands for the record were made on top of it,
/// so they go too. What the person wrote is kept as a problem. Gives the ids of all these commands.
pub fn refuse(tx: &Transaction, sent: &Command, key: &str) -> Result<Vec<String>> {
    let mut query =
        tx.prepare_cached("DELETE FROM outbox WHERE feature = ?1 AND entity_id = ?2 RETURNING command_id")?;
    let gone = query
        .query_map([&sent.feature, &sent.entity_id], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if key == "deleted" {
        tx.execute(
            "UPDATE records SET server = NULL WHERE feature = ?1 AND id = ?2",
            [&sent.feature, &sent.entity_id],
        )?;
    }
    let kept = tx.execute(
        "INSERT INTO problems (feature, workspace_id, entity_id, key, record, created_at_ms)
         SELECT feature, workspace_id, id, ?3, coalesce(local, server, x''), ?4 FROM records
         WHERE feature = ?1 AND id = ?2",
        params![sent.feature, sent.entity_id, key, now_ms()],
    )?;
    if kept == 0 {
        // Not about a record, such as a new workspace.
        add_problem(tx, &sent.feature, &sent.workspace_id, &sent.entity_id, key, &[])?;
    }
    show_server_copy(tx, &sent.feature, &sent.entity_id)?;
    // The server never had it.
    tx.execute(
        "DELETE FROM records WHERE feature = ?1 AND id = ?2 AND version = 0 AND server IS NULL",
        [&sent.feature, &sent.entity_id],
    )?;
    Ok(gone)
}

pub fn add_problem(
    tx: &Transaction,
    feature: &str,
    workspace_id: &str,
    entity_id: &str,
    key: &str,
    record: &[u8],
) -> Result<()> {
    tx.execute(
        "INSERT INTO problems (feature, workspace_id, entity_id, key, record, created_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![feature, workspace_id, entity_id, key, record, now_ms()],
    )?;
    Ok(())
}

/// A record someone may have changed elsewhere. Older versions are ignored.
pub fn apply(tx: &Transaction, feature: &str, record: &ServerRecord) -> Result<()> {
    let changed = tx.execute(
        "INSERT INTO records (feature, id, workspace_id, version, foreign_version, server)
         VALUES (?1, ?2, ?3, ?4, ?4, ?5)
         ON CONFLICT (feature, id) DO UPDATE
         SET version = excluded.version, foreign_version = excluded.version, server = excluded.server
         WHERE excluded.version > version",
        params![feature, record.id, record.workspace_id, record.version, record.data],
    )?;
    if changed > 0 && !has_unsent(tx, feature, &record.id)? {
        show_server_copy(tx, feature, &record.id)?;
    }
    Ok(())
}

pub fn apply_deleted(tx: &Transaction, feature: &str, id: &str, workspace_id: &str, version: i64) -> Result<()> {
    let changed = tx.execute(
        "INSERT INTO records (feature, id, workspace_id, version, foreign_version) VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT (feature, id) DO UPDATE
         SET version = excluded.version, foreign_version = excluded.version, server = NULL
         WHERE excluded.version > version",
        params![feature, id, workspace_id, version],
    )?;
    if changed > 0 && !has_unsent(tx, feature, id)? {
        show_server_copy(tx, feature, id)?;
    }
    Ok(())
}

/// The last step of a full reload: what the server didn't list is gone.
pub fn keep_only(tx: &Transaction, feature: &str, workspace_id: &str, ids: &[String]) -> Result<()> {
    tx.execute_batch("CREATE TEMP TABLE IF NOT EXISTS kept (id TEXT PRIMARY KEY); DELETE FROM kept;")?;
    let mut insert = tx.prepare_cached("INSERT OR IGNORE INTO kept VALUES (?1)")?;
    for id in ids {
        insert.execute([id])?;
    }
    tx.execute(
        "UPDATE records SET server = NULL,
             local = CASE WHEN EXISTS (SELECT 1 FROM outbox o WHERE o.feature = records.feature AND o.entity_id = records.id)
                     THEN local END
         WHERE feature = ?1 AND workspace_id = ?2 AND server IS NOT NULL AND id NOT IN (SELECT id FROM kept)",
        [feature, workspace_id],
    )?;
    Ok(())
}

pub fn version_of(db: &Connection, feature: &str, id: &str) -> Result<i64> {
    let version = db.query_row(
        "SELECT version FROM records WHERE feature = ?1 AND id = ?2",
        [feature, id],
        |row| row.get(0),
    );
    Ok(version.optional()?.unwrap_or(0))
}

pub fn place(db: &Connection, workspace_id: &str) -> Result<Option<i64>> {
    let seq = db.query_row(
        "SELECT seq FROM places WHERE workspace_id = ?1",
        [workspace_id],
        |row| row.get(0),
    );
    Ok(seq.optional()?)
}

pub fn set_place(tx: &Transaction, workspace_id: &str, seq: i64) -> Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO places VALUES (?1, ?2)",
        params![workspace_id, seq],
    )?;
    Ok(())
}

/// Erases every workspace this person isn't in any more, with what was waiting to be sent.
pub fn keep_workspaces(tx: &Transaction, ids: &[String]) -> Result<Vec<String>> {
    let mut query = tx.prepare(
        "SELECT workspace_id FROM records UNION SELECT workspace_id FROM places
         UNION SELECT workspace_id FROM deleted UNION SELECT workspace_id FROM unsaved",
    )?;
    let known = query
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    let gone: Vec<String> = known.into_iter().filter(|id| !ids.contains(id)).collect();
    for id in &gone {
        for table in [
            "records",
            "outbox",
            "problems",
            "places",
            "deleted",
            "set_aside",
            "unsaved",
        ] {
            tx.execute(&format!("DELETE FROM {table} WHERE workspace_id = ?1"), [id])?;
        }
    }
    Ok(gone)
}

pub fn answer(db: &Connection, name: &str) -> Result<Option<Vec<u8>>> {
    Ok(db
        .query_row("SELECT answer FROM answers WHERE name = ?1", [name], |row| row.get(0))
        .optional()?)
}

pub fn set_answer(tx: &Transaction, name: &str, answer: &[u8]) -> Result<()> {
    tx.execute("INSERT OR REPLACE INTO answers VALUES (?1, ?2)", params![name, answer])?;
    Ok(())
}

pub fn remove_answer(tx: &Transaction, name: &str) -> Result<()> {
    tx.execute("DELETE FROM answers WHERE name = ?1", [name])?;
    Ok(())
}

/// Forgets all the others.
pub fn keep_answers(tx: &Transaction, names: &[&str]) -> Result<()> {
    let marks = vec!["?"; names.len()].join(", ");
    let query = format!("DELETE FROM answers WHERE name NOT IN ({marks})");
    tx.execute(&query, rusqlite::params_from_iter(names))?;
    Ok(())
}

pub fn unsaved(db: &Connection, service: &str, id: &str) -> Result<Option<Vec<u8>>> {
    let data = db.query_row(
        "SELECT data FROM unsaved WHERE service = ?1 AND id = ?2",
        [service, id],
        |row| row.get(0),
    );
    Ok(data.optional()?)
}

pub fn unsaved_ids(db: &Connection, service: &str) -> Result<Vec<String>> {
    let mut query = db.prepare("SELECT id FROM unsaved WHERE service = ?1 ORDER BY id")?;
    let rows = query.query_map([service], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn set_unsaved(tx: &Transaction, service: &str, id: &str, workspace_id: &str, data: &[u8]) -> Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO unsaved VALUES (?1, ?2, ?3, ?4)",
        params![service, id, workspace_id, data],
    )?;
    Ok(())
}

pub fn remove_unsaved(tx: &Transaction, service: &str, id: &str) -> Result<()> {
    tx.execute("DELETE FROM unsaved WHERE service = ?1 AND id = ?2", [service, id])?;
    Ok(())
}

/// Unsent commands and problems.
pub fn counts(db: &Connection) -> Result<(i32, i32)> {
    Ok(db.query_row(
        "SELECT (SELECT count(*) FROM outbox), (SELECT count(*) FROM problems)",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?)
}

pub fn problems(db: &Connection) -> Result<Vec<Problem>> {
    let mut query = db.prepare("SELECT id, feature, workspace_id, entity_id, key, record FROM problems ORDER BY id")?;
    let rows = query.query_map([], |row| {
        Ok(Problem {
            id: row.get(0)?,
            feature: row.get(1)?,
            workspace_id: row.get(2)?,
            entity_id: row.get(3)?,
            key: row.get(4)?,
            record: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The feature shows it itself.
pub fn drop_problem(tx: &Transaction, feature: &str, entity_id: &str) -> Result<()> {
    tx.execute(
        "DELETE FROM problems WHERE feature = ?1 AND entity_id = ?2",
        [feature, entity_id],
    )?;
    Ok(())
}

pub fn dismiss(tx: &Transaction, id: i64) -> Result<()> {
    tx.execute("DELETE FROM problems WHERE id = ?1", [id])?;
    Ok(())
}
