use crate::database::{db, Storage};
use crate::schedule::next_due;
use crate::repo::append_event_to_connection;
use crate::tasks::create_plan;
use nomibot_core::*;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::de::DeserializeOwned;
use serde::Serialize;

const DAY_MS: u64 = 86_400_000;
const EVENT_BATCH: u32 = 500;

fn json<T: Serialize>(value: &T) -> Result<String, CoreError> {
    serde_json::to_string(value)
        .map_err(|_| CoreError::runtime("Could not save the automation.", false))
}

fn workflow_run_from_row(row: &Row<'_>) -> rusqlite::Result<WorkflowRunView> {
    Ok(WorkflowRunView {
        id: row.get(0)?,
        workflow_id: row.get(1)?,
        status: row.get(2)?,
        current_node: row.get(3)?,
        output: row
            .get::<_, Option<String>>(4)?
            .and_then(|s| serde_json::from_str(&s).ok()),
        started_at_ms: row.get::<_, i64>(5)? as u64,
        finished_at_ms: row.get::<_, Option<i64>>(6)?.map(|v| v as u64),
    })
}

fn from_json<T: DeserializeOwned>(row: &Row<'_>, column: usize) -> rusqlite::Result<T> {
    serde_json::from_str(&row.get::<_, String>(column)?).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

/// Saves when a workflow starts next, or forgets it when it has no active schedule.
pub(crate) fn plan_workflow(
    conn: &Connection,
    graph: &WorkflowGraph,
    after_ms: u64,
) -> Result<(), CoreError> {
    let schedule = graph.schedule.as_ref();
    let next = schedule.and_then(|s| next_due(s, after_ms, &chrono::Local));
    let saved = match next {
        Some(at) => conn.execute(
            "INSERT INTO workflow_schedules (workflow_id, next_due_at_ms) VALUES (?1, ?2)
             ON CONFLICT(workflow_id) DO UPDATE SET next_due_at_ms = excluded.next_due_at_ms",
            params![graph.id, at as i64],
        ),
        None => conn.execute(
            "DELETE FROM workflow_schedules WHERE workflow_id = ?1",
            params![graph.id],
        ),
    };
    db(saved, "save schedule").map(|_| ())
}

fn status_text(status: AutomationRunStatus) -> &'static str {
    match status {
        AutomationRunStatus::AwaitingApproval => "awaiting_approval",
        AutomationRunStatus::Running => "running",
        AutomationRunStatus::Succeeded => "succeeded",
        AutomationRunStatus::Failed => "failed",
        AutomationRunStatus::Cancelled => "cancelled",
        AutomationRunStatus::Skipped => "skipped",
    }
}

const AUTOMATION_COLUMNS: &str = "id, project_id, name, enabled, trigger_json, plan_json,
    require_approval, max_active_runs, max_runs_per_day, next_due_at_ms, event_cursor";

fn automation_from_row(row: &Row<'_>) -> rusqlite::Result<Automation> {
    Ok(Automation {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
        enabled: row.get(3)?,
        trigger: from_json(row, 4)?,
        plan: from_json(row, 5)?,
        require_approval: row.get(6)?,
        max_active_runs: row.get(7)?,
        max_runs_per_day: row.get(8)?,
        next_due_at_ms: row.get::<_, Option<i64>>(9)?.map(|v| v as u64),
        event_cursor: row.get::<_, i64>(10)? as u64,
    })
}

const RUN_COLUMNS: &str =
    "id, automation_id, status, plan_task_id, note, created_at_ms, finished_at_ms";

fn run_from_row(row: &Row<'_>) -> rusqlite::Result<AutomationRun> {
    Ok(AutomationRun {
        id: row.get(0)?,
        automation_id: row.get(1)?,
        status: match row.get::<_, String>(2)?.as_str() {
            "awaiting_approval" => AutomationRunStatus::AwaitingApproval,
            "running" => AutomationRunStatus::Running,
            "succeeded" => AutomationRunStatus::Succeeded,
            "cancelled" => AutomationRunStatus::Cancelled,
            "skipped" => AutomationRunStatus::Skipped,
            _ => AutomationRunStatus::Failed,
        },
        plan_task_id: row.get(3)?,
        note: row.get(4)?,
        created_at_ms: row.get::<_, i64>(5)? as u64,
        finished_at_ms: row.get::<_, Option<i64>>(6)?.map(|v| v as u64),
    })
}

fn find_automation(conn: &Connection, id: &str) -> Result<Automation, CoreError> {
    db(
        conn.query_row(
            &format!("SELECT {AUTOMATION_COLUMNS} FROM automations WHERE id = ?1"),
            params![id],
            automation_from_row,
        )
        .optional(),
        "read automation",
    )?
    .ok_or_else(|| CoreError::not_found("automation", id, "Automation not found."))
}

fn save_run(tx: &Transaction<'_>, run: &AutomationRun) -> Result<DomainEventEnvelope, CoreError> {
    db(
        tx.execute(
            "UPDATE automation_runs
             SET status = ?2, plan_task_id = ?3, note = ?4, finished_at_ms = ?5 WHERE id = ?1",
            params![
                run.id,
                status_text(run.status),
                run.plan_task_id,
                run.note,
                run.finished_at_ms.map(|v| v as i64)
            ],
        ),
        "save automation run",
    )?;
    append_event_to_connection(
        tx,
        DomainEvent::AutomationRunChanged {
            run_id: run.id.clone(),
            automation_id: run.automation_id.clone(),
            status: run.status,
        },
        run.finished_at_ms.unwrap_or(run.created_at_ms),
    )
}

fn count_runs(conn: &Connection, sql: &str, id: &str, since: u64) -> Result<u32, CoreError> {
    db(
        conn.query_row(sql, params![id, since as i64], |row| row.get(0)),
        "count automation runs",
    )
}

/// True when the plan behind a project event was started by this automation.
fn caused_by(
    conn: &Connection,
    automation_id: &str,
    event: &DomainEvent,
) -> Result<bool, CoreError> {
    let (sql, id) = match event {
        DomainEvent::TaskStatusChanged { task_id, .. } => (
            "SELECT EXISTS(SELECT 1 FROM automation_runs
             WHERE automation_id = ?1 AND plan_task_id = ?2)",
            task_id,
        ),
        DomainEvent::ArtifactApprovalResolved { approval_id, .. } => (
            "SELECT EXISTS(
                SELECT 1 FROM artifact_approvals a
                JOIN artifact_versions v
                  ON v.artifact_id = a.artifact_id AND v.version_number = a.version_number
                JOIN task_execution_attempts x
                  ON x.id = json_extract(v.provenance_json, '$.execution_id')
                JOIN tasks t ON t.id = x.task_id
                JOIN automation_runs r ON r.plan_task_id = t.parent_task_id
                WHERE r.automation_id = ?1 AND a.id = ?2)",
            approval_id,
        ),
        _ => return Ok(false),
    };
    db(
        conn.query_row(sql, params![automation_id, id], |row| row.get(0)),
        "trace automation event",
    )
}

fn matches_event(
    conn: &Connection,
    automation: &Automation,
    wanted: AutomationEvent,
    event: &DomainEvent,
) -> Result<bool, CoreError> {
    let (sql, id) = match (wanted, event) {
        (
            AutomationEvent::PlanSucceeded,
            DomainEvent::TaskStatusChanged {
                task_id,
                to: TaskStatus::Succeeded,
                ..
            },
        )
        | (
            AutomationEvent::PlanFailed,
            DomainEvent::TaskStatusChanged {
                task_id,
                to: TaskStatus::Failed,
                ..
            },
        ) => (
            "SELECT EXISTS(SELECT 1 FROM task_plans p JOIN tasks t ON t.id = p.task_id
             WHERE t.project_id = ?1 AND t.id = ?2)",
            task_id,
        ),
        (
            AutomationEvent::ArtifactApproved,
            DomainEvent::ArtifactApprovalResolved {
                artifact_id,
                decision: ArtifactApprovalDecision::Approve,
                ..
            },
        ) => (
            "SELECT EXISTS(SELECT 1 FROM artifacts WHERE project_id = ?1 AND id = ?2)",
            artifact_id,
        ),
        _ => return Ok(false),
    };
    let in_project: bool = db(
        conn.query_row(sql, params![automation.project_id, id], |row| row.get(0)),
        "match automation event",
    )?;
    Ok(in_project && !caused_by(conn, &automation.id, event)?)
}

/// Triggers that are ready to run, and where the automation should look next.
pub struct DueTriggers {
    pub keys: Vec<String>,
    pub next_due_at_ms: Option<u64>,
    pub event_cursor: u64,
}

impl Storage {
    pub fn save_automation(
        &self,
        draft: &AutomationDraft,
        now_ms: u64,
    ) -> Result<String, CoreError> {
        draft.validate()?;
        let cursor = self.latest_seq()?;
        self.with_conn_mut(|conn| {
            let tx = db(
                conn.transaction_with_behavior(TransactionBehavior::Immediate),
                "start saving automation",
            )?;
            let active: Option<bool> = db(
                tx.query_row(
                    "SELECT status = 'active' FROM projects WHERE id = ?1",
                    params![draft.project_id],
                    |row| row.get(0),
                )
                .optional(),
                "check automation project",
            )?;
            match active {
                Some(true) => {}
                Some(false) => {
                    return Err(CoreError::conflict(
                        "An archived project cannot run automations.",
                        None,
                    ))
                }
                None => {
                    return Err(CoreError::not_found(
                        "project",
                        &draft.project_id,
                        "Project not found.",
                    ))
                }
            }
            let mut next_due = draft.trigger.next_due(now_ms);
            let id = match &draft.id {
                Some(id) => {
                    let current = find_automation(&tx, id)?;
                    if current.project_id != draft.project_id {
                        return Err(CoreError::validation(
                            Some("project_id"),
                            "An automation cannot move to another project.",
                        ));
                    }
                    // Renaming an automation must not push its schedule back.
                    if current.enabled && current.trigger == draft.trigger {
                        next_due = current.next_due_at_ms;
                    }
                    id.clone()
                }
                None => uuid::Uuid::new_v4().to_string(),
            };
            db(
                tx.execute(
                    "INSERT INTO automations (id, project_id, name, enabled, trigger_json, plan_json,
                        require_approval, max_active_runs, max_runs_per_day, next_due_at_ms, event_cursor)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                     ON CONFLICT(id) DO UPDATE SET name = excluded.name,
                        event_cursor = CASE WHEN automations.enabled = 1
                            AND automations.trigger_json = excluded.trigger_json
                            THEN automations.event_cursor ELSE excluded.event_cursor END,
                        enabled = excluded.enabled, trigger_json = excluded.trigger_json,
                        plan_json = excluded.plan_json, require_approval = excluded.require_approval,
                        max_active_runs = excluded.max_active_runs,
                        max_runs_per_day = excluded.max_runs_per_day,
                        next_due_at_ms = excluded.next_due_at_ms",
                    params![
                        id,
                        draft.project_id,
                        draft.name.trim(),
                        draft.enabled,
                        json(&draft.trigger)?,
                        json(&draft.plan)?,
                        draft.require_approval,
                        draft.max_active_runs,
                        draft.max_runs_per_day,
                        next_due.map(|v| v as i64),
                        cursor as i64
                    ],
                ),
                "save automation",
            )?;
            db(tx.commit(), "save automation")?;
            Ok(id)
        })
    }

    pub fn get_automation(&self, id: &str) -> Result<Automation, CoreError> {
        self.with_conn(|conn| find_automation(conn, id))
    }

    pub fn delete_automation(&self, id: &str) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            find_automation(conn, id)?;
            db(
                conn.execute("DELETE FROM automations WHERE id = ?1", params![id]),
                "delete automation",
            )?;
            Ok(())
        })
    }

    /// Automations in one project, or every enabled automation in an active project.
    pub fn list_automations(&self, project_id: Option<&str>) -> Result<Vec<Automation>, CoreError> {
        self.with_conn(|conn| {
            let mut statement = db(
                conn.prepare(&format!(
                    "SELECT {AUTOMATION_COLUMNS} FROM automations
                     WHERE project_id = ?1 OR (?1 IS NULL AND enabled = 1 AND project_id IN
                        (SELECT id FROM projects WHERE status = 'active'))
                     ORDER BY name, id"
                )),
                "list automations",
            )?;
            let rows = db(
                statement.query_map(params![project_id], automation_from_row),
                "list automations",
            )?;
            db(rows.collect(), "list automations")
        })
    }

    pub fn list_automation_runs(
        &self,
        project_id: &str,
        limit: u32,
    ) -> Result<Vec<AutomationRun>, CoreError> {
        self.with_conn(|conn| {
            let mut statement = db(
                conn.prepare(&format!(
                    "SELECT {RUN_COLUMNS} FROM automation_runs WHERE automation_id IN
                        (SELECT id FROM automations WHERE project_id = ?1)
                     ORDER BY created_at_ms DESC, rowid DESC LIMIT ?2"
                )),
                "list automation runs",
            )?;
            let rows = db(
                statement.query_map(params![project_id, limit], run_from_row),
                "list automation runs",
            )?;
            db(rows.collect(), "list automation runs")
        })
    }

    /// Finds what should run now. Missed schedules collapse into a single catch-up.
    pub fn due_triggers(
        &self,
        automation: &Automation,
        now_ms: u64,
    ) -> Result<DueTriggers, CoreError> {
        let mut due = DueTriggers {
            keys: Vec::new(),
            next_due_at_ms: automation.next_due_at_ms,
            event_cursor: automation.event_cursor,
        };
        if let Some(at) = automation.next_due_at_ms.filter(|at| *at <= now_ms) {
            due.keys.push(format!("time:{at}"));
            due.next_due_at_ms = automation.trigger.next_due(now_ms);
        }
        if let AutomationTrigger::Event { event: wanted } = automation.trigger {
            let events = self.events_after(automation.event_cursor, EVENT_BATCH)?;
            self.with_conn(|conn| {
                for envelope in events {
                    due.event_cursor = envelope.seq;
                    if matches_event(conn, automation, wanted, &envelope.event)? {
                        due.keys.push(format!("event:{}", envelope.seq));
                    }
                }
                Ok(())
            })?;
        }
        Ok(due)
    }

    /// Saves progress after every due trigger has a run, so a crash repeats rather than loses work.
    pub fn advance_automation(&self, id: &str, due: &DueTriggers) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            db(
                conn.execute(
                    "UPDATE automations SET next_due_at_ms = ?2, event_cursor = ?3 WHERE id = ?1",
                    params![
                        id,
                        due.next_due_at_ms.map(|v| v as i64),
                        due.event_cursor as i64
                    ],
                ),
                "advance automation",
            )?;
            Ok(())
        })
    }

    /// Records one run for a trigger and starts its plan unless a limit or approval stops it.
    /// Returns `None` when this trigger already has a run.
    pub fn start_automation_run(
        &self,
        automation: &Automation,
        trigger_key: &str,
        blocked: Option<&str>,
        now_ms: u64,
    ) -> Result<Option<(AutomationRun, Vec<DomainEventEnvelope>)>, CoreError> {
        let first = self.try_start_run(automation, trigger_key, blocked, now_ms);
        match first {
            Err(error) if blocked.is_none() && !error.is_retryable() => {
                // For example, an assigned agent left the project. Keep a record of why.
                self.try_start_run(automation, trigger_key, Some(error.user_message()), now_ms)
            }
            other => other,
        }
    }

    fn try_start_run(
        &self,
        automation: &Automation,
        trigger_key: &str,
        blocked: Option<&str>,
        now_ms: u64,
    ) -> Result<Option<(AutomationRun, Vec<DomainEventEnvelope>)>, CoreError> {
        self.with_conn_mut(|conn| {
            let tx = db(
                conn.transaction_with_behavior(TransactionBehavior::Immediate),
                "start automation run",
            )?;
            let mut run = AutomationRun {
                id: uuid::Uuid::new_v4().to_string(),
                automation_id: automation.id.clone(),
                status: AutomationRunStatus::Running,
                plan_task_id: None,
                note: None,
                created_at_ms: now_ms,
                finished_at_ms: None,
            };
            let active = count_runs(
                &tx,
                "SELECT COUNT(*) FROM automation_runs WHERE automation_id = ?1 AND ?2 >= 0
                 AND status IN ('running', 'awaiting_approval')",
                &automation.id,
                0,
            )?;
            let today = count_runs(
                &tx,
                "SELECT COUNT(*) FROM automation_runs WHERE automation_id = ?1
                 AND created_at_ms > ?2 AND status <> 'skipped'",
                &automation.id,
                now_ms.saturating_sub(DAY_MS),
            )?;
            let inserted = db(
                tx.execute(
                    "INSERT OR IGNORE INTO automation_runs
                        (id, automation_id, trigger_key, status, created_at_ms)
                     VALUES (?1, ?2, ?3, 'running', ?4)",
                    params![run.id, automation.id, trigger_key, now_ms as i64],
                ),
                "record automation run",
            )?;
            if inserted == 0 {
                return Ok(None);
            }
            let mut events = Vec::new();
            let stop = |run: &mut AutomationRun, status, note: &str| {
                run.status = status;
                run.note = Some(note.to_owned());
                run.finished_at_ms = Some(now_ms);
            };
            if let Some(reason) = blocked {
                stop(&mut run, AutomationRunStatus::Failed, reason);
            } else if active >= automation.max_active_runs {
                stop(
                    &mut run,
                    AutomationRunStatus::Skipped,
                    "An earlier run was still going.",
                );
            } else if today >= automation.max_runs_per_day {
                stop(
                    &mut run,
                    AutomationRunStatus::Skipped,
                    "The daily run limit was reached.",
                );
            } else if automation.require_approval {
                run.status = AutomationRunStatus::AwaitingApproval;
            } else {
                let (plan_id, created) = create_plan(
                    &tx,
                    &run.id,
                    &automation.project_id,
                    &automation.plan,
                    true,
                    now_ms,
                )?;
                run.plan_task_id = Some(plan_id);
                events = created;
            }
            events.push(save_run(&tx, &run)?);
            db(tx.commit(), "start automation run")?;
            Ok(Some((run, events)))
        })
    }

    pub fn automation_for_run(&self, run_id: &str) -> Result<Automation, CoreError> {
        let id: Option<String> = self.with_conn(|conn| {
            db(
                conn.query_row(
                    "SELECT automation_id FROM automation_runs WHERE id = ?1",
                    params![run_id],
                    |row| row.get(0),
                )
                .optional(),
                "read automation run",
            )
        })?;
        self.get_automation(&id.ok_or_else(|| {
            CoreError::not_found("automation run", run_id, "Automation run not found.")
        })?)
    }

    pub fn resolve_automation_run(
        &self,
        run_id: &str,
        approve: bool,
        now_ms: u64,
    ) -> Result<Vec<DomainEventEnvelope>, CoreError> {
        let automation = self.automation_for_run(run_id)?;
        self.with_conn_mut(|conn| {
            let tx = db(
                conn.transaction_with_behavior(TransactionBehavior::Immediate),
                "resolve automation run",
            )?;
            let mut run = db(
                tx.query_row(
                    &format!("SELECT {RUN_COLUMNS} FROM automation_runs WHERE id = ?1"),
                    params![run_id],
                    run_from_row,
                ),
                "read automation run",
            )?;
            if run.status != AutomationRunStatus::AwaitingApproval {
                return Err(CoreError::conflict("This run was already decided.", None));
            }
            let mut events = Vec::new();
            if approve {
                let (plan_id, created) = create_plan(
                    &tx,
                    &run.id,
                    &automation.project_id,
                    &automation.plan,
                    true,
                    now_ms,
                )?;
                run.status = AutomationRunStatus::Running;
                run.plan_task_id = Some(plan_id);
                events = created;
            } else {
                run.status = AutomationRunStatus::Cancelled;
                run.note = Some("A person declined this run.".into());
                run.finished_at_ms = Some(now_ms);
            }
            events.push(save_run(&tx, &run)?);
            db(tx.commit(), "resolve automation run")?;
            Ok(events)
        })
    }

    /// Closes runs whose plans have finished.
    pub fn settle_automation_runs(
        &self,
        now_ms: u64,
    ) -> Result<Vec<DomainEventEnvelope>, CoreError> {
        self.with_conn_mut(|conn| {
            let tx = db(
                conn.transaction_with_behavior(TransactionBehavior::Immediate),
                "settle automation runs",
            )?;
            let finished: Vec<(AutomationRun, Option<String>)> = {
                let mut statement = db(
                    tx.prepare(
                        "SELECT r.id, r.automation_id, r.status, r.plan_task_id, r.note,
                                r.created_at_ms, r.finished_at_ms, t.status
                         FROM automation_runs r LEFT JOIN tasks t ON t.id = r.plan_task_id
                         WHERE r.status = 'running' AND (t.status IS NULL
                            OR t.status IN ('succeeded', 'failed', 'cancelled'))",
                    ),
                    "find finished runs",
                )?;
                let rows = db(
                    statement.query_map([], |row| Ok((run_from_row(row)?, row.get(7)?))),
                    "find finished runs",
                )?;
                db(rows.collect(), "find finished runs")?
            };
            let mut events = Vec::new();
            for (mut run, plan_status) in finished {
                run.status = match plan_status.as_deref() {
                    Some("succeeded") => AutomationRunStatus::Succeeded,
                    Some("failed") => AutomationRunStatus::Failed,
                    _ => AutomationRunStatus::Cancelled,
                };
                run.finished_at_ms = Some(now_ms);
                events.push(save_run(&tx, &run)?);
            }
            db(tx.commit(), "settle automation runs")?;
            Ok(events)
        })
    }

    /// Reserves a routine that is due, so two running apps never both start it.
    pub fn claim_due_routine(&self, routine: &RoutineSpec, now_ms: u64) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            let changed = db(
                conn.execute(
                    "UPDATE routines SET last_run_at_ms = ?2
                     WHERE id = ?1 AND enabled = 1 AND last_run_at_ms IS ?3",
                    params![
                        routine.id,
                        now_ms as i64,
                        routine.last_run_at_ms.map(|v| v as i64)
                    ],
                ),
                "claim routine",
            )?;
            Ok(changed == 1)
        })
    }

    /// Takes every workflow whose time has come and sets its next time.
    /// A workflow that missed many times while the app was closed is still due only once.
    pub fn claim_due_workflows(&self, now_ms: u64) -> Result<Vec<String>, CoreError> {
        self.with_conn_mut(|conn| {
            let tx = db(conn.transaction(), "start schedule")?;
            let due: Vec<(String, WorkflowGraph)> = {
                let mut statement = db(
                    tx.prepare(
                        "SELECT w.id, w.graph_json FROM workflow_schedules s
                         JOIN workflows w ON w.id = s.workflow_id
                         WHERE s.next_due_at_ms <= ?1 ORDER BY s.next_due_at_ms",
                    ),
                    "read schedules",
                )?;
                let rows = db(
                    statement.query_map(params![now_ms as i64], |row| {
                        Ok((row.get(0)?, from_json(row, 1)?))
                    }),
                    "read schedules",
                )?;
                db(rows.collect(), "read schedules")?
            };
            for (_, graph) in &due {
                plan_workflow(&tx, graph, now_ms)?;
            }
            db(tx.commit(), "save schedules")?;
            Ok(due.into_iter().map(|(id, _)| id).collect())
        })
    }

    pub fn get_workflow_run(&self, run_id: &str) -> Result<Option<WorkflowRunView>, CoreError> {
        self.with_conn(|conn| {
            db(
                conn.query_row(
                    "SELECT id, workflow_id, status, current_node, output_json, started_at_ms,
                            finished_at_ms
                     FROM workflow_runs WHERE id = ?1",
                    params![run_id],
                    workflow_run_from_row,
                )
                .optional(),
                "read workflow run",
            )
        })
    }

    /// Saves a new run, unless this workflow is still running or waiting for a person.
    pub fn start_workflow_run(&self, run: &WorkflowRunView) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            let added = db(
                conn.execute(
                    "INSERT INTO workflow_runs (id, workflow_id, status, current_node, started_at_ms)
                     SELECT ?1, ?2, ?3, ?4, ?5
                     WHERE NOT EXISTS (SELECT 1 FROM workflow_runs WHERE workflow_id = ?2
                                       AND status IN ('running', 'awaiting_approval'))",
                    params![
                        run.id,
                        run.workflow_id,
                        run.status,
                        run.current_node,
                        run.started_at_ms as i64
                    ],
                ),
                "start workflow run",
            )?;
            Ok(added == 1)
        })
    }

    /// Saves how far a run is. Returns false, and changes nothing, once it was stopped.
    pub fn update_workflow_run(&self, run: &WorkflowRunView) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            let changed = db(
                conn.execute(
                    "UPDATE workflow_runs
                     SET status = ?2, current_node = ?3, output_json = ?4, finished_at_ms = ?5
                     WHERE id = ?1 AND status = 'running'",
                    params![
                        run.id,
                        run.status,
                        run.current_node,
                        run.output.as_ref().map(|v| v.to_string()),
                        run.finished_at_ms.map(|v| v as i64)
                    ],
                ),
                "save workflow run",
            )?;
            Ok(changed == 1)
        })
    }

    pub fn stop_workflow_run(&self, run_id: &str, now_ms: u64) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            let changed = db(
                conn.execute(
                    "UPDATE workflow_runs SET status = 'stopped', finished_at_ms = ?2
                     WHERE id = ?1 AND status = 'running'",
                    params![run_id, now_ms as i64],
                ),
                "stop workflow run",
            )?;
            Ok(changed == 1)
        })
    }

    /// Nothing runs while the app is closed, so a run that was going then can never finish.
    pub fn close_interrupted_workflow_runs(&self, now_ms: u64) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            db(
                conn.execute(
                    "UPDATE workflow_runs SET status = 'interrupted', finished_at_ms = ?1
                     WHERE status = 'running'",
                    params![now_ms as i64],
                ),
                "close workflow runs",
            )?;
            Ok(())
        })
    }

    /// The last run of every workflow, the latest first.
    pub fn last_workflow_runs(&self) -> Result<Vec<WorkflowRunView>, CoreError> {
        self.with_conn(|conn| {
            let mut statement = db(
                conn.prepare(
                    "SELECT id, workflow_id, status, current_node, output_json, started_at_ms,
                            finished_at_ms
                     FROM workflow_runs
                     WHERE rowid IN (SELECT MAX(rowid) FROM workflow_runs GROUP BY workflow_id)
                     ORDER BY rowid DESC",
                ),
                "list workflow runs",
            )?;
            let rows = db(
                statement.query_map([], workflow_run_from_row),
                "list workflow runs",
            )?;
            db(rows.collect(), "list workflow runs")
        })
    }

    /// Takes a waiting workflow run so its approval can be used only once.
    pub fn claim_workflow_approval(&self, run_id: &str) -> Result<bool, CoreError> {
        self.with_conn(|conn| {
            let changed = db(
                conn.execute(
                    "UPDATE workflow_runs SET status = 'running'
                     WHERE id = ?1 AND status = 'awaiting_approval'",
                    params![run_id],
                ),
                "claim workflow approval",
            )?;
            Ok(changed == 1)
        })
    }
}
