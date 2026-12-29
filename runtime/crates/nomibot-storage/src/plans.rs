use crate::database::{db, Storage};
use crate::repo::append_event_to_connection;
use nomibot_core::{ArtifactInput, CoreError, DomainEvent, TaskDeliverable};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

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

pub struct DeletedOrganization {
    pub running_task_ids: Vec<String>,
    pub events: Vec<nomibot_core::DomainEventEnvelope>,
}

fn strings(conn: &Connection, sql: &str, id: &str) -> Result<Vec<String>, CoreError> {
    let mut statement = db(conn.prepare(sql), "read organization contents")?;
    let rows = db(
        statement.query_map(params![id], |row| row.get(0)),
        "read organization contents",
    )?;
    db(rows.collect(), "read organization contents")
}

impl Storage {
    /// Only the organization's owner on this host may delete it.
    pub fn delete_organization(
        &self,
        organization_id: &str,
        remove_unused_crew: bool,
        timestamp_ms: u64,
    ) -> Result<DeletedOrganization, CoreError> {
        self.with_conn_mut(|conn| {
            let tx = db(
                conn.transaction_with_behavior(TransactionBehavior::Immediate),
                "start organization removal",
            )?;
            let role: Option<String> = db(
                tx.query_row(
                    "SELECT m.role FROM organization_members m
                     JOIN meta ON meta.key = 'local_actor_id' AND meta.value = m.member_id
                     WHERE m.organization_id = ?1",
                    params![organization_id],
                    |row| row.get(0),
                )
                .optional(),
                "check organization ownership",
            )?;
            match role.as_deref() {
                Some("owner") => {}
                Some(_) => {
                    return Err(CoreError::permission_denied(
                        "Only the owner can delete an organization.",
                    ))
                }
                None => {
                    return Err(CoreError::not_found(
                        "organization",
                        organization_id,
                        "Organization not found.",
                    ))
                }
            }
            let shared: bool = db(
                tx.query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM artifact_inputs i
                        JOIN artifacts source ON source.id = i.input_artifact_id
                        JOIN projects sp ON sp.id = source.project_id
                        JOIN artifacts user ON user.id = i.artifact_id
                        JOIN projects up ON up.id = user.project_id
                        WHERE sp.organization_id = ?1 AND up.organization_id <> ?1
                    )",
                    params![organization_id],
                    |row| row.get(0),
                ),
                "check shared artifacts",
            )?;
            if shared {
                return Err(CoreError::conflict(
                    "Another organization built on artifacts from this one, so it cannot be deleted.",
                    None,
                ));
            }
            let running_task_ids = strings(
                &tx,
                "SELECT t.id FROM tasks t JOIN projects p ON p.id = t.project_id
                 WHERE p.organization_id = ?1 AND t.status = 'in_progress'",
                organization_id,
            )?;
            let crew = strings(
                &tx,
                "SELECT id FROM agents WHERE base_soul_id LIKE '%/%' AND id IN (
                    SELECT pa.agent_id FROM project_agents pa
                    JOIN projects p ON p.id = pa.project_id WHERE p.organization_id = ?1
                    UNION
                    SELECT da.agent_id FROM department_agents da
                    JOIN departments d ON d.id = da.department_id WHERE d.organization_id = ?1
                 )",
                organization_id,
            )?;
            db(
                tx.execute(
                    "DELETE FROM organizations WHERE id = ?1",
                    params![organization_id],
                ),
                "delete organization",
            )?;
            let mut events = vec![append_event_to_connection(
                &tx,
                DomainEvent::OrganizationDeleted {
                    organization_id: organization_id.to_owned(),
                },
                timestamp_ms,
            )?];
            for agent_id in crew.into_iter().filter(|_| remove_unused_crew) {
                let removed = db(
                    tx.execute(
                        "DELETE FROM agents WHERE id = ?1
                         AND NOT EXISTS (SELECT 1 FROM project_agents WHERE agent_id = ?1)
                         AND NOT EXISTS (SELECT 1 FROM department_agents WHERE agent_id = ?1)",
                        params![agent_id],
                    ),
                    "remove unused crew",
                )?;
                if removed > 0 {
                    events.push(append_event_to_connection(
                        &tx,
                        DomainEvent::AgentDeleted { agent_id },
                        timestamp_ms,
                    )?);
                }
            }
            db(tx.commit(), "finish organization removal")?;
            Ok(DeletedOrganization {
                running_task_ids,
                events,
            })
        })
    }

    pub fn organization_agent_ids(&self, organization_id: &str) -> Result<Vec<String>, CoreError> {
        self.with_conn(|conn| {
            strings(
                conn,
                "SELECT DISTINCT pa.agent_id FROM project_agents pa
                 JOIN projects p ON p.id = pa.project_id WHERE p.organization_id = ?1",
                organization_id,
            )
        })
    }
}
