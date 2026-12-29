use crate::database::{db, Storage};
use crate::executions::enqueue_attempt_in_transaction;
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
    pub events: Vec<DomainEventEnvelope>,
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
        parent_task_id: row.get(12)?,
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
                created_at_ms, updated_at_ms, parent_task_id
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
    parent_task_id: Option<&'a str>,
    title: &'a str,
    description: &'a str,
    priority: TaskPriority,
    assignee: Option<&'a TaskAssignee>,
    /// Plan steps are created before their parent starts.
    planned: bool,
}

fn create_task(
    tx: &Transaction<'_>,
    command_id: &str,
    draft: NewTask<'_>,
    timestamp_ms: u64,
) -> Result<(Task, DomainEventEnvelope), CoreError> {
    ensure_project_active(tx, draft.project_id)?;
    if let Some(parent_task_id) = draft.parent_task_id {
        let parent = require_task(tx, parent_task_id)?;
        if parent.project_id != draft.project_id {
            return Err(CoreError::validation(
                Some("parent_task_id"),
                "Parent and child tasks must belong to the same project.",
            ));
        }
        if parent.status != TaskStatus::InProgress && !draft.planned {
            return Err(CoreError::conflict(
                "Only an in-progress task can create a subtask.",
                None,
            ));
        }
    }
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
        parent_task_id: draft.parent_task_id.map(ToOwned::to_owned),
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
            created_at_ms, updated_at_ms, parent_task_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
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
            timestamp_ms as i64,
            task.parent_task_id
        ],
    )
    .map_err(|error| CoreError::runtime(format!("Could not create task: {error}"), false))?;
    let event = append_event_to_connection_with_metadata(
        tx,
        DomainEvent::TaskCreated {
            task_id: task.id.clone(),
            project_id: task.project_id.clone(),
            parent_task_id: task.parent_task_id.clone(),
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
    if status == TaskStatus::Succeeded {
        let has_incomplete_children: bool = tx
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM tasks child
                    WHERE child.parent_task_id = ?1 AND child.status <> 'succeeded'
                )",
                params![task_id],
                |row| row.get(0),
            )
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not check child task completion: {error}"),
                    false,
                )
            })?;
        if has_incomplete_children {
            return Err(CoreError::conflict(
                "Complete every delegated subtask before completing this task.",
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

fn dispatch_ready_subtasks(
    tx: &Transaction<'_>,
    command_id: &str,
    parent_task_id: &str,
    timestamp_ms: u64,
) -> Result<Vec<DomainEventEnvelope>, CoreError> {
    let parent = require_task(tx, parent_task_id)?;
    ensure_project_active(tx, &parent.project_id)?;
    if parent.status != TaskStatus::InProgress {
        return Err(CoreError::conflict(
            "Only an in-progress supervisor task can dispatch subtasks.",
            None,
        ));
    }
    let child_ids = {
        let mut statement = tx
            .prepare(
                "SELECT child.id
                 FROM tasks child
                 WHERE child.project_id = ?1
                   AND child.parent_task_id = ?2
                   AND child.status = 'pending'
                   AND child.assignee_kind = 'agent'
                   AND NOT EXISTS (
                       SELECT 1
                       FROM task_dependencies dependency
                       JOIN tasks prerequisite ON prerequisite.id = dependency.depends_on_task_id
                       WHERE dependency.task_id = child.id
                         AND prerequisite.status <> 'succeeded'
                   )
                 ORDER BY child.created_at_ms, child.id",
            )
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not prepare subtask dispatch: {error}"),
                    false,
                )
            })?;
        let rows = statement
            .query_map(params![parent.project_id, parent_task_id], |row| {
                row.get::<_, String>(0)
            })
            .map_err(|error| {
                CoreError::runtime(format!("Could not query ready subtasks: {error}"), false)
            })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| {
            CoreError::runtime(format!("Could not decode ready subtasks: {error}"), false)
        })?
    };

    let mut events = Vec::with_capacity(child_ids.len() * 2);
    for child_id in child_ids {
        if let Some(event) = set_task_status(
            tx,
            command_id,
            &child_id,
            TaskStatus::InProgress,
            timestamp_ms,
        )? {
            events.push(event);
        }
        let (_, event) = enqueue_attempt_in_transaction(tx, command_id, &child_id, timestamp_ms)?;
        events.push(event);
    }
    Ok(events)
}

fn cancel_active_attempts(
    tx: &Transaction<'_>,
    command_id: &str,
    task_id: &str,
    timestamp_ms: u64,
) -> Result<Vec<DomainEventEnvelope>, CoreError> {
    let task = require_task(tx, task_id)?;
    let attempt_ids = {
        let mut statement = tx
            .prepare(
                "SELECT id FROM task_execution_attempts
                 WHERE task_id = ?1
                   AND status IN ('queued', 'running', 'awaiting_approval', 'awaiting_children')
                 ORDER BY attempt_number",
            )
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not prepare task cancellation: {error}"),
                    false,
                )
            })?;
        let rows = statement
            .query_map(params![task_id], |row| row.get::<_, String>(0))
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not query task attempts to cancel: {error}"),
                    false,
                )
            })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| {
            CoreError::runtime(
                format!("Could not decode task attempts to cancel: {error}"),
                false,
            )
        })?
    };
    let mut events = Vec::with_capacity(attempt_ids.len());
    for attempt_id in attempt_ids {
        tx.execute(
            "UPDATE task_execution_attempts
             SET status = 'cancelled', lease_owner = NULL, lease_expires_at_ms = NULL,
                 updated_at_ms = ?1, finished_at_ms = ?1
             WHERE id = ?2",
            params![timestamp_ms as i64, attempt_id],
        )
        .map_err(|error| {
            CoreError::runtime(
                format!("Could not cancel task execution attempt: {error}"),
                false,
            )
        })?;
        events.push(append_event_to_connection_with_metadata(
            tx,
            DomainEvent::ExecutionAttemptFinished {
                attempt_id,
                task_id: task_id.to_owned(),
                status: ExecutionAttemptStatus::Cancelled,
            },
            timestamp_ms,
            Some(&task.correlation_id),
            Some(command_id),
        )?);
    }
    Ok(events)
}

pub(crate) fn resume_waiting_parent(
    tx: &Transaction<'_>,
    command_id: &str,
    parent_task_id: &str,
    timestamp_ms: u64,
) -> Result<Option<DomainEventEnvelope>, CoreError> {
    let parent = require_task(tx, parent_task_id)?;
    if parent.status != TaskStatus::InProgress {
        return Ok(None);
    }
    let children_complete: bool = tx
        .query_row(
            "SELECT NOT EXISTS(
                SELECT 1 FROM tasks
                WHERE parent_task_id = ?1 AND status <> 'succeeded'
            )",
            params![parent_task_id],
            |row| row.get(0),
        )
        .map_err(|error| {
            CoreError::runtime(
                format!("Could not check delegated completion: {error}"),
                false,
            )
        })?;
    if !children_complete {
        return Ok(None);
    }
    let attempt_id: Option<String> = tx
        .query_row(
            "SELECT id FROM task_execution_attempts
             WHERE task_id = ?1 AND status = 'awaiting_children'",
            params![parent_task_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| {
            CoreError::runtime(
                format!("Could not find waiting supervisor attempt: {error}"),
                false,
            )
        })?;
    let Some(attempt_id) = attempt_id else {
        return Ok(None);
    };
    tx.execute(
        "UPDATE task_execution_attempts
         SET status = 'queued', available_at_ms = ?1, updated_at_ms = ?1
         WHERE id = ?2 AND status = 'awaiting_children'",
        params![timestamp_ms as i64, attempt_id],
    )
    .map_err(|error| {
        CoreError::runtime(
            format!("Could not resume supervisor execution: {error}"),
            false,
        )
    })?;
    append_event_to_connection_with_metadata(
        tx,
        DomainEvent::ExecutionAttemptResumed {
            attempt_id,
            task_id: parent_task_id.to_owned(),
            reason: "children".into(),
        },
        timestamp_ms,
        Some(&parent.correlation_id),
        Some(command_id),
    )
    .map(Some)
}

fn fail_waiting_ancestors(
    tx: &Transaction<'_>,
    command_id: &str,
    failed_task: &Task,
    timestamp_ms: u64,
) -> Result<Vec<DomainEventEnvelope>, CoreError> {
    let mut events = Vec::new();
    let mut parent_task_id = failed_task.parent_task_id.clone();
    while let Some(parent_id) = parent_task_id {
        let parent = require_task(tx, &parent_id)?;
        if parent.status != TaskStatus::InProgress {
            break;
        }
        let waiting_attempt: Option<String> = tx
            .query_row(
                "SELECT id FROM task_execution_attempts
                 WHERE task_id = ?1 AND status = 'awaiting_children'",
                params![parent_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not find parent execution to fail: {error}"),
                    false,
                )
            })?;
        let Some(attempt_id) = waiting_attempt else {
            break;
        };
        tx.execute(
            "UPDATE task_execution_attempts
             SET status = 'failed', updated_at_ms = ?1, finished_at_ms = ?1
             WHERE id = ?2 AND status = 'awaiting_children'",
            params![timestamp_ms as i64, attempt_id],
        )
        .map_err(|error| {
            CoreError::runtime(
                format!("Could not fail supervisor execution: {error}"),
                false,
            )
        })?;
        events.push(append_event_to_connection_with_metadata(
            tx,
            DomainEvent::ExecutionAttemptFinished {
                attempt_id,
                task_id: parent_id.clone(),
                status: ExecutionAttemptStatus::Failed,
            },
            timestamp_ms,
            Some(&parent.correlation_id),
            Some(command_id),
        )?);
        events.extend(set_task_status_and_dispatch_ready_children(
            tx,
            command_id,
            &parent_id,
            TaskStatus::Failed,
            timestamp_ms,
        )?);
        parent_task_id = parent.parent_task_id;
    }
    Ok(events)
}

pub(crate) fn set_task_status_and_dispatch_ready_children(
    tx: &Transaction<'_>,
    command_id: &str,
    task_id: &str,
    status: TaskStatus,
    timestamp_ms: u64,
) -> Result<Vec<DomainEventEnvelope>, CoreError> {
    let task = require_task(tx, task_id)?;
    let mut events = set_task_status(tx, command_id, task_id, status, timestamp_ms)?
        .into_iter()
        .collect::<Vec<_>>();
    if status == TaskStatus::InProgress && is_plan(tx, task_id)? {
        events.extend(dispatch_ready_subtasks(tx, command_id, task_id, timestamp_ms)?);
    }
    if status == TaskStatus::Succeeded {
        if let Some(ref parent_task_id) = task.parent_task_id {
            let parent = require_task(tx, parent_task_id)?;
            if parent.status == TaskStatus::InProgress {
                events.extend(dispatch_ready_subtasks(
                    tx,
                    command_id,
                    parent_task_id,
                    timestamp_ms,
                )?);
                if let Some(event) =
                    resume_waiting_parent(tx, command_id, parent_task_id, timestamp_ms)?
                {
                    events.push(event);
                }
                if is_plan(tx, parent_task_id)? && children_succeeded(tx, parent_task_id)? {
                    events.extend(set_task_status_and_dispatch_ready_children(
                        tx,
                        command_id,
                        parent_task_id,
                        TaskStatus::Succeeded,
                        timestamp_ms,
                    )?);
                }
            }
        }
    }
    if matches!(status, TaskStatus::Cancelled | TaskStatus::Failed) {
        let descendant_ids = {
            let mut statement = tx
                .prepare(
                    "WITH RECURSIVE descendants(id, depth) AS (
                        SELECT id, 1 FROM tasks WHERE parent_task_id = ?1
                        UNION ALL
                        SELECT child.id, descendants.depth + 1
                        FROM tasks child
                        JOIN descendants ON child.parent_task_id = descendants.id
                    )
                    SELECT task.id
                    FROM tasks task
                    JOIN descendants ON descendants.id = task.id
                    WHERE task.status IN ('pending', 'in_progress')
                    ORDER BY descendants.depth DESC, task.id",
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not find delegated tasks to cancel: {error}"),
                        false,
                    )
                })?;
            let rows = statement
                .query_map(params![task_id], |row| row.get::<_, String>(0))
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not query delegated tasks to cancel: {error}"),
                        false,
                    )
                })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|error| {
                CoreError::runtime(
                    format!("Could not decode delegated tasks to cancel: {error}"),
                    false,
                )
            })?
        };
        for descendant_id in descendant_ids {
            events.extend(set_task_status(
                tx,
                command_id,
                &descendant_id,
                TaskStatus::Cancelled,
                timestamp_ms,
            )?);
        }
        let cancelled_attempts = cancel_active_attempts(tx, command_id, task_id, timestamp_ms)?;
        events.extend(cancelled_attempts);
        for descendant_id in {
            let mut statement = tx
                .prepare(
                    "WITH RECURSIVE descendants(id) AS (
                        SELECT id FROM tasks WHERE parent_task_id = ?1
                        UNION ALL
                        SELECT child.id
                        FROM tasks child
                        JOIN descendants ON child.parent_task_id = descendants.id
                    )
                    SELECT id FROM descendants",
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not enumerate delegated tasks: {error}"),
                        false,
                    )
                })?;
            let rows = statement
                .query_map(params![task_id], |row| row.get::<_, String>(0))
                .map_err(|error| {
                    CoreError::runtime(format!("Could not query delegated tasks: {error}"), false)
                })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|error| {
                CoreError::runtime(format!("Could not decode delegated tasks: {error}"), false)
            })?
        } {
            events.extend(cancel_active_attempts(
                tx,
                command_id,
                &descendant_id,
                timestamp_ms,
            )?);
        }
    }
    if matches!(status, TaskStatus::Failed | TaskStatus::Cancelled) {
        events.extend(fail_waiting_ancestors(tx, command_id, &task, timestamp_ms)?);
        if let Some(parent_task_id) = &task.parent_task_id {
            // A plan cannot finish without every step, so it stops at the first loss.
            if is_plan(tx, parent_task_id)?
                && require_task(tx, parent_task_id)?.status == TaskStatus::InProgress
            {
                events.extend(set_task_status_and_dispatch_ready_children(
                    tx,
                    command_id,
                    parent_task_id,
                    TaskStatus::Failed,
                    timestamp_ms,
                )?);
            }
        }
    }
    Ok(events)
}

pub(crate) fn is_plan(conn: &Connection, task_id: &str) -> Result<bool, CoreError> {
    db(
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM task_plans WHERE task_id = ?1)",
            params![task_id],
            |row| row.get(0),
        ),
        "check task plan",
    )
}

fn children_succeeded(conn: &Connection, parent_task_id: &str) -> Result<bool, CoreError> {
    db(
        conn.query_row(
            "SELECT NOT EXISTS(
                SELECT 1 FROM tasks WHERE parent_task_id = ?1 AND status <> 'succeeded'
            )",
            params![parent_task_id],
            |row| row.get(0),
        ),
        "check plan steps",
    )
}

/// Assigning a step of a running plan can make it ready to run.
fn assign_and_dispatch(
    tx: &Transaction<'_>,
    command_id: &str,
    task_id: &str,
    assignee: Option<&TaskAssignee>,
    timestamp_ms: u64,
) -> Result<Vec<DomainEventEnvelope>, CoreError> {
    let mut events: Vec<_> = assign_task(tx, command_id, task_id, assignee, timestamp_ms)?
        .into_iter()
        .collect();
    if let Some(parent_id) = require_task(tx, task_id)?.parent_task_id {
        if is_plan(tx, &parent_id)?
            && require_task(tx, &parent_id)?.status == TaskStatus::InProgress
        {
            events.extend(dispatch_ready_subtasks(tx, command_id, &parent_id, timestamp_ms)?);
        }
    }
    Ok(events)
}

pub(crate) fn create_plan(
    tx: &Transaction<'_>,
    command_id: &str,
    project_id: &str,
    plan: &TaskPlanDraft,
    start: bool,
    timestamp_ms: u64,
) -> Result<(String, Vec<DomainEventEnvelope>), CoreError> {
    let (parent, event) = create_task(
        tx,
        command_id,
        NewTask {
            project_id,
            parent_task_id: None,
            title: &plan.title,
            description: &plan.description,
            priority: TaskPriority::Normal,
            assignee: None,
            planned: true,
        },
        timestamp_ms,
    )?;
    let mut events = vec![event];
    db(
        tx.execute(
            "INSERT INTO task_plans (task_id) VALUES (?1)",
            params![parent.id],
        ),
        "save task plan",
    )?;
    events.extend(create_plan_steps(
        tx,
        command_id,
        project_id,
        &parent.id,
        plan,
        timestamp_ms,
    )?);
    if start {
        events.extend(set_task_status_and_dispatch_ready_children(
            tx,
            command_id,
            &parent.id,
            TaskStatus::InProgress,
            timestamp_ms,
        )?);
    }
    Ok((parent.id, events))
}

fn require_plan(conn: &Connection, task_id: &str) -> Result<Task, CoreError> {
    if !is_plan(conn, task_id)? {
        return Err(CoreError::not_found("plan", task_id, "Plan not found."));
    }
    require_task(conn, task_id)
}

/// Nothing has run yet, so the old steps have no history to keep.
fn update_plan(
    tx: &Transaction<'_>,
    command_id: &str,
    task_id: &str,
    plan: &TaskPlanDraft,
    timestamp_ms: u64,
) -> Result<Vec<DomainEventEnvelope>, CoreError> {
    let current = require_plan(tx, task_id)?;
    if current.status != TaskStatus::Pending {
        return Err(CoreError::conflict(
            "This plan has already started, so its steps can't change.",
            None,
        ));
    }
    db(
        tx.execute(
            "DELETE FROM tasks WHERE parent_task_id = ?1",
            params![task_id],
        ),
        "replace plan steps",
    )?;
    db(
        tx.execute(
            "UPDATE tasks SET title = ?2, description = ?3, updated_at_ms = ?4 WHERE id = ?1",
            params![task_id, plan.title, plan.description, timestamp_ms as i64],
        ),
        "update plan",
    )?;
    create_plan_steps(
        tx,
        command_id,
        &current.project_id,
        task_id,
        plan,
        timestamp_ms,
    )
}

/// Puts unfinished steps back in line and starts the plan again.
fn resume_plan(
    tx: &Transaction<'_>,
    command_id: &str,
    task_id: &str,
    timestamp_ms: u64,
) -> Result<Vec<DomainEventEnvelope>, CoreError> {
    let plan = require_plan(tx, task_id)?;
    if !matches!(plan.status, TaskStatus::Failed | TaskStatus::Cancelled) {
        return Err(CoreError::conflict(
            "Only a plan that stopped can carry on.",
            None,
        ));
    }
    let stopped = {
        let mut statement = db(
            tx.prepare(
                "SELECT id FROM tasks
                 WHERE (id = ?1 OR parent_task_id = ?1) AND status IN ('failed', 'cancelled')
                 ORDER BY created_at_ms, rowid",
            ),
            "find stopped steps",
        )?;
        let rows = db(
            statement.query_map(params![task_id], |row| row.get::<_, String>(0)),
            "find stopped steps",
        )?;
        db(rows.collect::<Result<Vec<_>, _>>(), "find stopped steps")?
    };
    let mut events = Vec::new();
    for id in stopped {
        let from = require_task(tx, &id)?.status;
        db(
            tx.execute(
                "UPDATE tasks SET status = 'pending', updated_at_ms = ?2 WHERE id = ?1",
                params![id, timestamp_ms as i64],
            ),
            "reopen step",
        )?;
        events.push(append_event_to_connection_with_metadata(
            tx,
            DomainEvent::TaskStatusChanged {
                task_id: id,
                from,
                to: TaskStatus::Pending,
            },
            timestamp_ms,
            Some(&plan.correlation_id),
            Some(command_id),
        )?);
    }
    events.extend(set_task_status_and_dispatch_ready_children(
        tx,
        command_id,
        task_id,
        TaskStatus::InProgress,
        timestamp_ms,
    )?);
    Ok(events)
}

fn create_plan_steps(
    tx: &Transaction<'_>,
    command_id: &str,
    project_id: &str,
    plan_id: &str,
    plan: &TaskPlanDraft,
    timestamp_ms: u64,
) -> Result<Vec<DomainEventEnvelope>, CoreError> {
    let mut events = Vec::new();
    let mut ids = std::collections::HashMap::new();
    for index in plan.execution_order()? {
        let step = &plan.steps[index];
        let (task, event) = create_task(
            tx,
            command_id,
            NewTask {
                project_id,
                parent_task_id: Some(plan_id),
                title: &step.title,
                description: &step.description,
                priority: step.priority,
                assignee: step.assignee.as_ref(),
                planned: true,
            },
            timestamp_ms,
        )?;
        events.push(event);
        for key in &step.depends_on {
            let prerequisite: &String = &ids[key.as_str()];
            events.extend(add_task_dependency(
                tx,
                command_id,
                &task.id,
                prerequisite,
                timestamp_ms,
            )?);
        }
        if let Some(spec) = &step.deliverable {
            if let Some(artifact_id) = &spec.revises_artifact_id {
                let in_project: bool = db(
                    tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM artifacts WHERE id = ?1 AND project_id = ?2)",
                        params![artifact_id, project_id],
                        |row| row.get(0),
                    ),
                    "check the artifact to revise",
                )?;
                if !in_project {
                    return Err(CoreError::not_found(
                        "artifact",
                        artifact_id,
                        "The artifact to revise is not in this project.",
                    ));
                }
            }
            let spec_json = serde_json::to_string(spec)
                .map_err(|_| CoreError::runtime("Could not save the deliverable.", false))?;
            db(
                tx.execute(
                    "INSERT INTO task_deliverables (task_id, spec_json, revises_task_id)
                     VALUES (?1, ?2, ?3)",
                    params![
                        task.id,
                        spec_json,
                        spec.revises_step.as_deref().map(|key| &ids[key])
                    ],
                ),
                "save task deliverable",
            )?;
        }
        ids.insert(step.key.as_str(), task.id);
    }
    Ok(events)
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
    let depends_on_parent: bool = tx
        .query_row(
            "WITH RECURSIVE ancestors(task_id) AS (
                SELECT parent_task_id FROM tasks
                WHERE id = ?1 AND parent_task_id IS NOT NULL
                UNION ALL
                SELECT parent.parent_task_id
                FROM tasks parent
                JOIN ancestors child ON parent.id = child.task_id
                WHERE parent.parent_task_id IS NOT NULL
             )
             SELECT EXISTS(SELECT 1 FROM ancestors WHERE task_id = ?2)",
            params![task_id, depends_on_task_id],
            |row| row.get(0),
        )
        .map_err(|error| {
            CoreError::runtime(format!("Could not check task hierarchy: {error}"), false)
        })?;
    if depends_on_parent {
        return Err(CoreError::validation(
            Some("depends_on_task_id"),
            "A delegated task cannot depend on its parent or an ancestor task.",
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
                    events: Vec::new(),
                });
            }

            let (result, events) = match command {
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
                            parent_task_id: None,
                            title,
                            description,
                            priority: *priority,
                            assignee: assignee.as_ref(),
                            planned: false,
                        },
                        timestamp_ms,
                    )?;
                    (CommandResult::Created { id: task.id }, vec![event])
                }
                Command::CreateSubtask {
                    parent_task_id,
                    title,
                    description,
                    priority,
                    assignee,
                } => {
                    let parent = require_task(&tx, parent_task_id)?;
                    let (task, event) = create_task(
                        &tx,
                        command_id,
                        NewTask {
                            project_id: &parent.project_id,
                            parent_task_id: Some(parent_task_id),
                            title,
                            description,
                            priority: *priority,
                            assignee: assignee.as_ref(),
                            planned: false,
                        },
                        timestamp_ms,
                    )?;
                    (CommandResult::Created { id: task.id }, vec![event])
                }
                Command::CreateTaskPlan {
                    project_id,
                    plan,
                    start,
                } => {
                    let (task_id, events) =
                        create_plan(&tx, command_id, project_id, plan, *start, timestamp_ms)?;
                    (CommandResult::Created { id: task_id }, events)
                }
                Command::UpdateTaskPlan { task_id, plan } => (
                    CommandResult::Ack,
                    update_plan(&tx, command_id, task_id, plan, timestamp_ms)?,
                ),
                Command::ResumeTaskPlan { task_id } => (
                    CommandResult::Ack,
                    resume_plan(&tx, command_id, task_id, timestamp_ms)?,
                ),
                Command::StartTaskPlan { task_id } => {
                    if !is_plan(&tx, task_id)? {
                        return Err(CoreError::not_found("plan", task_id, "Plan not found."));
                    }
                    let events = set_task_status_and_dispatch_ready_children(
                        &tx,
                        command_id,
                        task_id,
                        TaskStatus::InProgress,
                        timestamp_ms,
                    )?;
                    (CommandResult::Ack, events)
                }
                Command::DispatchReadySubtasks { parent_task_id } => (
                    CommandResult::Ack,
                    dispatch_ready_subtasks(&tx, command_id, parent_task_id, timestamp_ms)?,
                ),
                Command::AssignTask { task_id, assignee } => (
                    CommandResult::Ack,
                    assign_and_dispatch(&tx, command_id, task_id, assignee.as_ref(), timestamp_ms)?,
                ),
                Command::SetTaskStatus { task_id, status } => (
                    CommandResult::Ack,
                    set_task_status_and_dispatch_ready_children(
                        &tx,
                        command_id,
                        task_id,
                        *status,
                        timestamp_ms,
                    )?,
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
                    )?
                    .into_iter()
                    .collect(),
                ),
                _ => {
                    return Err(CoreError::validation(
                        Some("command"),
                        "Expected a project task command.",
                    ));
                }
            };
            let committed_seq = events
                .last()
                .map(|event| event.seq)
                .map(Ok)
                .unwrap_or_else(|| current_sequence(&tx))?;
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
                events,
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
                            created_at_ms, updated_at_ms, parent_task_id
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

    pub fn list_task_children(&self, task_id: &str) -> Result<Vec<Task>, CoreError> {
        self.with_conn(|conn| {
            let parent = require_task(conn, task_id)?;
            let mut statement = conn
                .prepare(
                    "SELECT id, project_id, title, description, status, priority,
                            assignee_kind, assignee_id, created_by, correlation_id,
                            created_at_ms, updated_at_ms, parent_task_id
                     FROM tasks
                     WHERE project_id = ?1 AND parent_task_id = ?2
                     ORDER BY created_at_ms, rowid",
                )
                .map_err(|error| {
                    CoreError::runtime(format!("Could not list child tasks: {error}"), false)
                })?;
            let children = statement
                .query_map(params![parent.project_id, task_id], task_from_row)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not query child tasks: {error}"), false)
                })?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| {
                    CoreError::runtime(format!("Could not decode child tasks: {error}"), false)
                })?;
            Ok(children)
        })
    }
}
