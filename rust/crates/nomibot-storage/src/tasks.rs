use crate::database::Storage;
use crate::repo::append_event_to_connection_with_metadata;
use nomibot_core::*;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::de::DeserializeOwned;
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub struct TaskCommandResult {
    pub result: CommandResult,
    pub committed_seq: u64,
    pub event: Option<DomainEventEnvelope>,
}

fn enum_from_db<T: DeserializeOwned>(value: String, column: usize) -> rusqlite::Result<T> {
    serde_json::from_value(Value::String(value)).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

fn task_from_row(row: &Row<'_>) -> rusqlite::Result<Task> {
    let status = enum_from_db(row.get(4)?, 4)?;
    let priority = enum_from_db(row.get(5)?, 5)?;
    let assignee_kind: Option<String> = row.get(6)?;
    let assignee_id: Option<String> = row.get(7)?;
    let assignee = match (assignee_kind, assignee_id) {
        (Some(kind), Some(participant_id)) => Some(TaskAssignee {
            participant_id,
            participant_kind: enum_from_db(kind, 6)?,
        }),
        (None, None) => None,
        _ => {
            return Err(rusqlite::Error::InvalidColumnType(
                6,
                "assignee".into(),
                rusqlite::types::Type::Null,
            ));
        }
    };
    Ok(Task {
        id: row.get(0)?,
        project_id: row.get(1)?,
        title: row.get(2)?,
        description: row.get(3)?,
        status,
        priority,
        assignee,
        created_by: row.get(8)?,
        correlation_id: row.get(9)?,
        created_at_ms: row.get::<_, i64>(10)? as u64,
        updated_at_ms: row.get::<_, i64>(11)? as u64,
    })
}

fn query_task(conn: &Connection, task_id: &str) -> Result<Option<Task>, CoreError> {
    conn.query_row(
        "SELECT id, project_id, title, description, status, priority,
                assignee_kind, assignee_id, created_by, correlation_id,
                created_at_ms, updated_at_ms
         FROM tasks WHERE id = ?1",
        params![task_id],
        task_from_row,
    )
    .optional()
    .map_err(|error| CoreError::runtime(format!("Could not read task: {error}"), false))
}

fn require_task(conn: &Connection, task_id: &str) -> Result<Task, CoreError> {
    query_task(conn, task_id)?
        .ok_or_else(|| CoreError::not_found("task", task_id, "Task not found."))
}

fn task_dependency_from_row(row: &Row<'_>) -> rusqlite::Result<TaskDependency> {
    Ok(TaskDependency {
        task_id: row.get(0)?,
        depends_on_task_id: row.get(1)?,
        created_at_ms: row.get::<_, i64>(2)? as u64,
    })
}

fn assignment_columns(assignee: Option<&TaskAssignee>) -> (Option<&'static str>, Option<&str>) {
    match assignee {
        Some(assignee) => (
            Some(match assignee.participant_kind {
                ParticipantKind::OrganizationMember => "organization_member",
                ParticipantKind::Agent => "agent",
            }),
            Some(assignee.participant_id.as_str()),
        ),
        None => (None, None),
    }
}

fn project_status(conn: &Connection, project_id: &str) -> Result<Option<String>, CoreError> {
    let status: Option<String> = conn
        .query_row(
            "SELECT status FROM projects WHERE id = ?1",
            params![project_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| {
            CoreError::runtime(format!("Could not verify task project: {error}"), false)
        })?;
    Ok(status)
}

fn ensure_project_exists(conn: &Connection, project_id: &str) -> Result<(), CoreError> {
    project_status(conn, project_id)?
        .map(|_| ())
        .ok_or_else(|| CoreError::not_found("project", project_id, "Project not found."))
}

fn ensure_project_active(conn: &Connection, project_id: &str) -> Result<(), CoreError> {
    let status = project_status(conn, project_id)?;
    match status.as_deref() {
        None => Err(CoreError::not_found(
            "project",
            project_id,
            "Project not found.",
        )),
        Some("active") => Ok(()),
        Some(_) => Err(CoreError::conflict(
            "Tasks cannot be added to an archived project.",
            None,
        )),
    }
}

fn ensure_assignee_in_project(
    conn: &Connection,
    project_id: &str,
    assignee: &TaskAssignee,
) -> Result<(), CoreError> {
    let exists: bool = match assignee.participant_kind {
        ParticipantKind::Agent => conn.query_row(
            "SELECT EXISTS(
                    SELECT 1 FROM project_agents
                    WHERE project_id = ?1 AND agent_id = ?2
                )",
            params![project_id, assignee.participant_id],
            |row| row.get(0),
        ),
        ParticipantKind::OrganizationMember => conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM project_members
                WHERE project_id = ?1 AND member_id = ?2
            )",
            params![project_id, assignee.participant_id],
            |row| row.get(0),
        ),
    }
    .map_err(|error| {
        CoreError::runtime(format!("Could not verify project assignee: {error}"), false)
    })?;
    if !exists {
        return Err(CoreError::not_found(
            "project participant",
            &assignee.participant_id,
            "Task assignees must be participants in the task's project.",
        ));
    }
    Ok(())
}

fn current_sequence(conn: &Connection) -> Result<u64, CoreError> {
    conn.query_row(
        "SELECT COALESCE(MAX(seq), 0) FROM domain_events",
        [],
        |row| row.get::<_, i64>(0),
    )
    .map(|seq| seq as u64)
    .map_err(|error| CoreError::runtime(format!("Could not read event sequence: {error}"), false))
}

fn receipt(
    conn: &Connection,
    command_id: &str,
) -> Result<Option<(String, String, u64)>, CoreError> {
    conn.query_row(
        "SELECT request_hash, result_json, committed_seq
         FROM task_command_receipts WHERE command_id = ?1",
        params![command_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, i64>(2)? as u64)),
    )
    .optional()
    .map_err(|error| {
        CoreError::runtime(
            format!("Could not read task command receipt: {error}"),
            false,
        )
    })
}

fn insert_receipt(
    tx: &Transaction<'_>,
    command_id: &str,
    request_hash: &str,
    result: &CommandResult,
    committed_seq: u64,
    timestamp_ms: u64,
) -> Result<(), CoreError> {
    let result_json = serde_json::to_string(result).map_err(|error| {
        CoreError::runtime(
            format!("Could not encode task command result: {error}"),
            false,
        )
    })?;
    tx.execute(
        "INSERT INTO task_command_receipts
            (command_id, request_hash, result_json, committed_seq, created_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            command_id,
            request_hash,
            result_json,
            committed_seq as i64,
            timestamp_ms as i64
        ],
    )
    .map_err(|error| {
        CoreError::runtime(
            format!("Could not save task command receipt: {error}"),
            false,
        )
    })?;
    Ok(())
}

fn request_hash(command: &Command) -> Result<String, CoreError> {
    let payload = serde_json::to_vec(command).map_err(|error| {
        CoreError::runtime(format!("Could not encode task command: {error}"), false)
    })?;
    Ok(hex::encode(Sha256::digest(payload)))
}

fn status_string(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Pending => "pending",
        TaskStatus::InProgress => "in_progress",
        TaskStatus::Succeeded => "succeeded",
        TaskStatus::Failed => "failed",
        TaskStatus::Cancelled => "cancelled",
    }
}

fn status_label(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Pending => "pending",
        TaskStatus::InProgress => "in progress",
        TaskStatus::Succeeded => "succeeded",
        TaskStatus::Failed => "failed",
        TaskStatus::Cancelled => "cancelled",
    }
}

fn priority_string(priority: TaskPriority) -> &'static str {
    match priority {
        TaskPriority::Low => "low",
        TaskPriority::Normal => "normal",
        TaskPriority::High => "high",
        TaskPriority::Urgent => "urgent",
    }
}

struct NewTask<'a> {
    project_id: &'a str,
    title: &'a str,
    description: &'a str,
    priority: TaskPriority,
    assignee: Option<&'a TaskAssignee>,
}

fn create_task(
    tx: &Transaction<'_>,
    command_id: &str,
    draft: NewTask<'_>,
    timestamp_ms: u64,
) -> Result<(Task, DomainEventEnvelope), CoreError> {
    ensure_project_active(tx, draft.project_id)?;
    if let Some(assignee) = draft.assignee {
        ensure_assignee_in_project(tx, draft.project_id, assignee)?;
    }
    let created_by: String = tx
        .query_row(
            "SELECT value FROM meta WHERE key = 'local_actor_id'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| {
            CoreError::runtime(format!("Could not read task creator: {error}"), false)
        })?
        .ok_or_else(|| {
            CoreError::lifecycle("Create an organization before creating project tasks.")
        })?;

    let task_id = uuid::Uuid::new_v4().to_string();
    let task = Task {
        id: task_id.clone(),
        project_id: draft.project_id.to_owned(),
        title: draft.title.to_owned(),
        description: draft.description.to_owned(),
        status: TaskStatus::Pending,
        priority: draft.priority,
        assignee: draft.assignee.cloned(),
        created_by,
        correlation_id: task_id,
        created_at_ms: timestamp_ms,
        updated_at_ms: timestamp_ms,
    };
    let (assignee_kind, assignee_id) = assignment_columns(task.assignee.as_ref());
    tx.execute(
        "INSERT INTO tasks (
            id, project_id, title, description, status, priority,
            assignee_kind, assignee_id, created_by, correlation_id,
            created_at_ms, updated_at_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            task.id,
            task.project_id,
            task.title,
            task.description,
            status_string(task.status),
            priority_string(task.priority),
            assignee_kind,
            assignee_id,
            task.created_by,
            task.correlation_id,
            timestamp_ms as i64,
            timestamp_ms as i64
        ],
    )
    .map_err(|error| CoreError::runtime(format!("Could not create task: {error}"), false))?;
    let event = append_event_to_connection_with_metadata(
        tx,
        DomainEvent::TaskCreated {
            task_id: task.id.clone(),
            project_id: task.project_id.clone(),
        },
        timestamp_ms,
        Some(&task.correlation_id),
        Some(command_id),
    )?;
    Ok((task, event))
}

fn assign_task(
    tx: &Transaction<'_>,
    command_id: &str,
    task_id: &str,
    assignee: Option<&TaskAssignee>,
    timestamp_ms: u64,
) -> Result<Option<DomainEventEnvelope>, CoreError> {
    let task = require_task(tx, task_id)?;
    ensure_project_active(tx, &task.project_id)?;
    if task.status != TaskStatus::Pending {
        return Err(CoreError::conflict(
            "Only pending tasks can be reassigned.",
            None,
        ));
    }
    if let Some(assignee) = assignee {
        ensure_assignee_in_project(tx, &task.project_id, assignee)?;
    }
    if task.assignee == assignee.cloned() {
        return Ok(None);
    }
    let (assignee_kind, assignee_id) = assignment_columns(assignee);
    tx.execute(
        "UPDATE tasks SET assignee_kind = ?1, assignee_id = ?2, updated_at_ms = ?3
         WHERE id = ?4",
        params![assignee_kind, assignee_id, timestamp_ms as i64, task_id],
    )
    .map_err(|error| CoreError::runtime(format!("Could not assign task: {error}"), false))?;
    append_event_to_connection_with_metadata(
        tx,
        DomainEvent::TaskAssigned {
            task_id: task_id.to_owned(),
            assignee: assignee.cloned(),
        },
        timestamp_ms,
        Some(&task.correlation_id),
        Some(command_id),
    )
    .map(Some)
}

fn transition_allowed(from: TaskStatus, to: TaskStatus) -> bool {
    matches!(
        (from, to),
        (TaskStatus::Pending, TaskStatus::InProgress)
            | (TaskStatus::Pending, TaskStatus::Cancelled)
            | (TaskStatus::InProgress, TaskStatus::Succeeded)
            | (TaskStatus::InProgress, TaskStatus::Failed)
            | (TaskStatus::InProgress, TaskStatus::Cancelled)
    )
}

fn set_task_status(
    tx: &Transaction<'_>,
    command_id: &str,
    task_id: &str,
    status: TaskStatus,
    timestamp_ms: u64,
) -> Result<Option<DomainEventEnvelope>, CoreError> {
    let task = require_task(tx, task_id)?;
    ensure_project_active(tx, &task.project_id)?;
    if task.status == status {
        return Ok(None);
    }
    if !transition_allowed(task.status, status) {
        return Err(CoreError::conflict(
            format!(
                "A task cannot move from {} to {}.",
                status_label(task.status),
                status_label(status)
            ),
            None,
        ));
    }
    if status == TaskStatus::InProgress {
        let has_incomplete_dependencies: bool = tx
            .query_row(
                "SELECT EXISTS(
                    SELECT 1
                    FROM task_dependencies d
                    JOIN tasks prerequisite ON prerequisite.id = d.depends_on_task_id
                    WHERE d.task_id = ?1 AND prerequisite.status <> 'succeeded'
                )",
                params![task_id],
                |row| row.get(0),
            )
            .map_err(|error| {
                CoreError::runtime(format!("Could not check task dependencies: {error}"), false)
            })?;
        if has_incomplete_dependencies {
            return Err(CoreError::conflict(
                "Complete every prerequisite before starting this task.",
                None,
            ));
        }
    }
    tx.execute(
        "UPDATE tasks SET status = ?1, updated_at_ms = ?2 WHERE id = ?3",
        params![status_string(status), timestamp_ms as i64, task_id],
    )
    .map_err(|error| CoreError::runtime(format!("Could not change task status: {error}"), false))?;
    append_event_to_connection_with_metadata(
        tx,
        DomainEvent::TaskStatusChanged {
            task_id: task_id.to_owned(),
            from: task.status,
            to: status,
        },
        timestamp_ms,
        Some(&task.correlation_id),
        Some(command_id),
    )
    .map(Some)
}

fn would_create_dependency_cycle(
    conn: &Connection,
    task_id: &str,
    depends_on_task_id: &str,
) -> Result<bool, CoreError> {
    conn.query_row(
        "WITH RECURSIVE prerequisites(task_id) AS (
            SELECT depends_on_task_id FROM task_dependencies WHERE task_id = ?2
            UNION
            SELECT d.depends_on_task_id
            FROM task_dependencies d
            JOIN prerequisites p ON d.task_id = p.task_id
         )
         SELECT EXISTS(SELECT 1 FROM prerequisites WHERE task_id = ?1)",
        params![task_id, depends_on_task_id],
        |row| row.get(0),
    )
    .map_err(|error| {
        CoreError::runtime(
            format!("Could not validate task dependency: {error}"),
            false,
        )
    })
}

fn add_task_dependency(
    tx: &Transaction<'_>,
    command_id: &str,
    task_id: &str,
    depends_on_task_id: &str,
    timestamp_ms: u64,
) -> Result<Option<DomainEventEnvelope>, CoreError> {
    let task = require_task(tx, task_id)?;
    let prerequisite = require_task(tx, depends_on_task_id)?;
    ensure_project_active(tx, &task.project_id)?;
    if task.project_id != prerequisite.project_id {
        return Err(CoreError::validation(
            Some("depends_on_task_id"),
            "Task dependencies must belong to the same project.",
        ));
    }
    if task.status != TaskStatus::Pending {
        return Err(CoreError::conflict(
            "Dependencies can only be changed on pending tasks.",
            None,
        ));
    }
    let already_exists: bool = tx
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM task_dependencies
                WHERE task_id = ?1 AND depends_on_task_id = ?2
            )",
            params![task_id, depends_on_task_id],
            |row| row.get(0),
        )
        .map_err(|error| {
            CoreError::runtime(format!("Could not check task dependency: {error}"), false)
        })?;
    if already_exists {
        return Ok(None);
    }
    if would_create_dependency_cycle(tx, task_id, depends_on_task_id)? {
        return Err(CoreError::validation(
            Some("depends_on_task_id"),
            "Task dependencies cannot contain a cycle.",
        ));
    }
    tx.execute(
        "INSERT INTO task_dependencies (task_id, depends_on_task_id, created_at_ms)
         VALUES (?1, ?2, ?3)",
        params![task_id, depends_on_task_id, timestamp_ms as i64],
    )
    .map_err(|error| {
        CoreError::runtime(format!("Could not add task dependency: {error}"), false)
    })?;
    append_event_to_connection_with_metadata(
        tx,
        DomainEvent::TaskDependencyAdded {
            task_id: task_id.to_owned(),
            depends_on_task_id: depends_on_task_id.to_owned(),
        },
        timestamp_ms,
        Some(&task.correlation_id),
        Some(command_id),
    )
    .map(Some)
}

fn read_dependencies(
    conn: &Connection,
    task_id: &str,
    dependents: bool,
) -> Result<Vec<TaskDependency>, CoreError> {
    let query = if dependents {
        "SELECT task_id, depends_on_task_id, created_at_ms
         FROM task_dependencies WHERE depends_on_task_id = ?1
         ORDER BY created_at_ms, task_id"
    } else {
        "SELECT task_id, depends_on_task_id, created_at_ms
         FROM task_dependencies WHERE task_id = ?1
         ORDER BY created_at_ms, depends_on_task_id"
    };
    let mut statement = conn.prepare(query).map_err(|error| {
        CoreError::runtime(format!("Could not read task dependencies: {error}"), false)
    })?;
    let dependencies = statement
        .query_map(params![task_id], task_dependency_from_row)
        .map_err(|error| {
            CoreError::runtime(format!("Could not query task dependencies: {error}"), false)
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| {
            CoreError::runtime(
                format!("Could not decode task dependencies: {error}"),
                false,
            )
        });
    dependencies
}

impl Storage {
    pub fn apply_task_command(
        &self,
        command_id: &str,
        command: &Command,
        timestamp_ms: u64,
    ) -> Result<TaskCommandResult, CoreError> {
        if command_id.trim().is_empty() {
            return Err(CoreError::validation(
                Some("command_id"),
                "Command ID is required.",
            ));
        }
        command.validate()?;
        let request_hash = request_hash(command)?;
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not start task command: {error}"), false)
                })?;
            if let Some((stored_hash, result_json, committed_seq)) = receipt(&tx, command_id)? {
                if stored_hash != request_hash {
                    return Err(CoreError::conflict(
                        "A command ID cannot be reused with a different task payload.",
                        None,
                    ));
                }
                let result = serde_json::from_str(&result_json).map_err(|error| {
                    CoreError::runtime(
                        format!("Could not decode task command receipt: {error}"),
                        false,
                    )
                })?;
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not finish task command replay: {error}"),
                        false,
                    )
                })?;
                return Ok(TaskCommandResult {
                    result,
                    committed_seq,
                    event: None,
                });
            }

            let (result, event) = match command {
                Command::CreateTask {
                    project_id,
                    title,
                    description,
                    priority,
                    assignee,
                } => {
                    let (task, event) = create_task(
                        &tx,
                        command_id,
                        NewTask {
                            project_id,
                            title,
                            description,
                            priority: *priority,
                            assignee: assignee.as_ref(),
                        },
                        timestamp_ms,
                    )?;
                    (CommandResult::Created { id: task.id }, Some(event))
                }
                Command::AssignTask { task_id, assignee } => (
                    CommandResult::Ack,
                    assign_task(&tx, command_id, task_id, assignee.as_ref(), timestamp_ms)?,
                ),
                Command::SetTaskStatus { task_id, status } => (
                    CommandResult::Ack,
                    set_task_status(&tx, command_id, task_id, *status, timestamp_ms)?,
                ),
                Command::AddTaskDependency {
                    task_id,
                    depends_on_task_id,
                } => (
                    CommandResult::Ack,
                    add_task_dependency(
                        &tx,
                        command_id,
                        task_id,
                        depends_on_task_id,
                        timestamp_ms,
                    )?,
                ),
                _ => {
                    return Err(CoreError::validation(
                        Some("command"),
                        "Expected a project task command.",
                    ));
                }
            };
            let committed_seq = match &event {
                Some(event) => event.seq,
                None => current_sequence(&tx)?,
            };
            insert_receipt(
                &tx,
                command_id,
                &request_hash,
                &result,
                committed_seq,
                timestamp_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(format!("Could not commit task command: {error}"), false)
            })?;
            Ok(TaskCommandResult {
                result,
                committed_seq,
                event,
            })
        })
    }

    pub fn get_task(&self, task_id: &str) -> Result<Option<Task>, CoreError> {
        self.with_conn(|conn| query_task(conn, task_id))
    }

    pub fn list_tasks(&self, project_id: &str) -> Result<Vec<Task>, CoreError> {
        self.with_conn(|conn| {
            ensure_project_exists(conn, project_id)?;
            let mut statement = conn
                .prepare(
                    "SELECT id, project_id, title, description, status, priority,
                            assignee_kind, assignee_id, created_by, correlation_id,
                            created_at_ms, updated_at_ms
                     FROM tasks WHERE project_id = ?1
                     ORDER BY created_at_ms, id",
                )
                .map_err(|error| {
                    CoreError::runtime(format!("Could not list project tasks: {error}"), false)
                })?;
            let tasks = statement
                .query_map(params![project_id], task_from_row)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not query project tasks: {error}"), false)
                })?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| {
                    CoreError::runtime(format!("Could not decode project tasks: {error}"), false)
                });
            tasks
        })
    }

    pub fn list_task_dependencies(&self, task_id: &str) -> Result<Vec<TaskDependency>, CoreError> {
        self.with_conn(|conn| {
            require_task(conn, task_id)?;
            read_dependencies(conn, task_id, false)
        })
    }

    pub fn list_task_dependents(&self, task_id: &str) -> Result<Vec<TaskDependency>, CoreError> {
        self.with_conn(|conn| {
            require_task(conn, task_id)?;
            read_dependencies(conn, task_id, true)
        })
    }
}
