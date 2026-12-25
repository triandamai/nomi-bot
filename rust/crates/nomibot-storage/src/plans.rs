use crate::database::{db, Storage};
use nomibot_core::{ArtifactInput, CoreError, TaskDeliverable};
use rusqlite::{params, Connection, OptionalExtension};

fn read_deliverable(
    conn: &Connection,
    task_id: &str,
) -> Result<Option<TaskDeliverable>, CoreError> {
    let row = db(
        conn.query_row(
            "SELECT spec_json, revises_task_id, artifact_id, version_number
             FROM task_deliverables WHERE task_id = ?1",
            params![task_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get::<_, Option<i64>>(3)?,
                ))
            },
        )
        .optional(),
        "read task deliverable",
    )?;
    row.map(|(spec, revises_task_id, artifact_id, version)| {
        Ok(TaskDeliverable {
            task_id: task_id.to_owned(),
            spec: serde_json::from_str(&spec)
                .map_err(|_| CoreError::runtime("A saved deliverable is not readable.", false))?,
            revises_task_id,
            artifact_id,
            version: version.map(|v| v as u64),
        })
    })
    .transpose()
}

impl Storage {
    pub fn is_task_plan(&self, task_id: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| crate::tasks::is_plan(conn, task_id))
    }

    pub fn get_task_deliverable(
        &self,
        task_id: &str,
    ) -> Result<Option<TaskDeliverable>, CoreError> {
        self.with_conn(|conn| read_deliverable(conn, task_id))
    }

    pub fn record_task_deliverable(
        &self,
        task_id: &str,
        artifact_id: &str,
        version: u64,
    ) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            db(
                conn.execute(
                    "UPDATE task_deliverables SET artifact_id = ?2, version_number = ?3
                     WHERE task_id = ?1",
                    params![task_id, artifact_id, version as i64],
                ),
                "record task deliverable",
            )?;
            Ok(())
        })
    }

    /// The artifact version an execution attempt already saved, if it got that far.
    pub fn artifact_for_execution(
        &self,
        attempt_id: &str,
    ) -> Result<Option<ArtifactInput>, CoreError> {
        self.with_conn(|conn| {
            db(
                conn.query_row(
                    "SELECT artifact_id, version_number FROM artifact_versions
                     WHERE json_extract(provenance_json, '$.execution_id') = ?1
                     ORDER BY created_at_ms DESC LIMIT 1",
                    params![attempt_id],
                    |row| {
                        Ok(ArtifactInput {
                            artifact_id: row.get(0)?,
                            version: row.get::<_, i64>(1)? as u64,
                        })
                    },
                )
                .optional(),
                "find the saved artifact",
            )
        })
    }
}
