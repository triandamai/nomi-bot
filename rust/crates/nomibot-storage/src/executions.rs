use crate::database::Storage;
use crate::repo::append_event_to_connection_with_metadata;
use crate::tasks::{resume_waiting_parent, set_task_status_and_dispatch_ready_children};
use nomibot_core::*;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const MAX_EXECUTION_CHECKPOINT_BYTES: usize = 256 * 1024;
pub const MAX_EXECUTION_LEASE_MS: u64 = 60 * 60 * 1_000;
pub const MAX_EXECUTION_ATTEMPTS: u32 = 3;
const RETRY_BASE_DELAY_MS: u64 = 1_000;
const RETRY_MAX_DELAY_MS: u64 = 60_000;

#[derive(Debug)]
pub struct ExecutionOperation<T> {
    pub value: T,
    pub committed_seq: u64,
    pub event: Option<DomainEventEnvelope>,
    pub additional_events: Vec<DomainEventEnvelope>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ExecutionOperationReceipt {
    attempt_id: Option<String>,
    lease_generation: u64,
    checkpoint_revision: u64,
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

fn attempt_from_row(row: &Row<'_>) -> rusqlite::Result<ExecutionAttempt> {
    let checkpoint_json: Option<String> = row.get(9)?;
    let checkpoint = checkpoint_json
        .map(|raw| {
            serde_json::from_str(&raw).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    9,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })
        .transpose()?;
    Ok(ExecutionAttempt {
        id: row.get(0)?,
        task_id: row.get(1)?,
        attempt_number: row.get::<_, i64>(2)? as u32,
        status: enum_from_db(row.get(3)?, 3)?,
        lease_owner: row.get(4)?,
        lease_generation: row.get::<_, i64>(5)? as u64,
        lease_expires_at_ms: row.get::<_, Option<i64>>(6)?.map(|value| value as u64),
        available_at_ms: row.get::<_, i64>(7)? as u64,
        approval_request_id: row.get(8)?,
        checkpoint,
        checkpoint_revision: row.get::<_, i64>(10)? as u64,
        created_at_ms: row.get::<_, i64>(11)? as u64,
        updated_at_ms: row.get::<_, i64>(12)? as u64,
        finished_at_ms: row.get::<_, Option<i64>>(13)?.map(|value| value as u64),
    })
}

fn load_attempt(
    conn: &Connection,
    attempt_id: &str,
) -> Result<Option<ExecutionAttempt>, CoreError> {
    conn.query_row(
        "SELECT id, task_id, attempt_number, status, lease_owner, lease_generation,
                lease_expires_at_ms, available_at_ms, approval_request_id,
                checkpoint_json, checkpoint_revision, created_at_ms, updated_at_ms,
                finished_at_ms
         FROM task_execution_attempts WHERE id = ?1",
        params![attempt_id],
        attempt_from_row,
    )
    .optional()
    .map_err(|error| {
        CoreError::runtime(format!("Could not read execution attempt: {error}"), false)
    })
}

fn require_attempt(conn: &Connection, attempt_id: &str) -> Result<ExecutionAttempt, CoreError> {
    load_attempt(conn, attempt_id)?.ok_or_else(|| {
        CoreError::not_found(
            "execution attempt",
            attempt_id,
            "Execution attempt not found.",
        )
    })
}

fn status_string(status: ExecutionAttemptStatus) -> &'static str {
    match status {
        ExecutionAttemptStatus::Queued => "queued",
        ExecutionAttemptStatus::Running => "running",
        ExecutionAttemptStatus::AwaitingApproval => "awaiting_approval",
        ExecutionAttemptStatus::AwaitingChildren => "awaiting_children",
        ExecutionAttemptStatus::Succeeded => "succeeded",
        ExecutionAttemptStatus::Failed => "failed",
        ExecutionAttemptStatus::Cancelled => "cancelled",
    }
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

fn operation_hash<T: Serialize>(kind: &str, request: &T) -> Result<String, CoreError> {
    let payload = serde_json::to_vec(&(kind, request)).map_err(|error| {
        CoreError::runtime(
            format!("Could not encode execution operation: {error}"),
            false,
        )
    })?;
    Ok(hex::encode(Sha256::digest(payload)))
}

fn load_operation_receipt(
    conn: &Connection,
    operation_id: &str,
    request_hash: &str,
) -> Result<Option<(ExecutionOperationReceipt, u64)>, CoreError> {
    let stored: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT request_hash, result_json, committed_seq
             FROM execution_operation_receipts WHERE operation_id = ?1",
            params![operation_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| {
            CoreError::runtime(format!("Could not read execution receipt: {error}"), false)
        })?;
    let Some((stored_hash, result_json, committed_seq)) = stored else {
        return Ok(None);
    };
    if stored_hash != request_hash {
        return Err(CoreError::conflict(
            "An execution operation ID cannot be reused with a different request.",
            None,
        ));
    }
    let receipt = serde_json::from_str(&result_json).map_err(|error| {
        CoreError::runtime(
            format!("Could not decode execution receipt: {error}"),
            false,
        )
    })?;
    Ok(Some((receipt, committed_seq as u64)))
}

fn save_operation_receipt(
    tx: &Transaction<'_>,
    operation_id: &str,
    request_hash: &str,
    receipt: &ExecutionOperationReceipt,
    committed_seq: u64,
    timestamp_ms: u64,
) -> Result<(), CoreError> {
    let result_json = serde_json::to_string(receipt).map_err(|error| {
        CoreError::runtime(
            format!("Could not encode execution receipt: {error}"),
            false,
        )
    })?;
    tx.execute(
        "INSERT INTO execution_operation_receipts
            (operation_id, request_hash, result_json, committed_seq, created_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            operation_id,
            request_hash,
            result_json,
            committed_seq as i64,
            timestamp_ms as i64
        ],
    )
    .map_err(|error| {
        CoreError::runtime(format!("Could not save execution receipt: {error}"), false)
    })?;
    Ok(())
}

fn validate_operation_id(operation_id: &str) -> Result<(), CoreError> {
    if operation_id.trim().is_empty() {
        return Err(CoreError::validation(
            Some("operation_id"),
            "Execution operation ID is required.",
        ));
    }
    Ok(())
}

fn validate_worker_id(worker_id: &str) -> Result<(), CoreError> {
    if worker_id.trim().is_empty() || worker_id.chars().count() > 128 {
        return Err(CoreError::validation(
            Some("worker_id"),
            "Worker ID must contain 1 to 128 characters.",
        ));
    }
    Ok(())
}

fn lease_expiry(now_ms: u64, lease_duration_ms: u64) -> Result<u64, CoreError> {
    if lease_duration_ms == 0 || lease_duration_ms > MAX_EXECUTION_LEASE_MS {
        return Err(CoreError::validation(
            Some("lease_duration_ms"),
            format!("Lease duration must be between 1 and {MAX_EXECUTION_LEASE_MS} milliseconds."),
        ));
    }
    let expires_at = now_ms.checked_add(lease_duration_ms).ok_or_else(|| {
        CoreError::validation(Some("lease_duration_ms"), "Lease expiry is out of range.")
    })?;
    i64::try_from(now_ms)
        .and_then(|_| i64::try_from(expires_at))
        .map_err(|_| {
            CoreError::validation(Some("lease_duration_ms"), "Lease expiry is out of range.")
        })?;
    Ok(expires_at)
}

fn validate_timestamp(now_ms: u64) -> Result<(), CoreError> {
    i64::try_from(now_ms)
        .map(|_| ())
        .map_err(|_| CoreError::validation(Some("timestamp_ms"), "Timestamp is out of range."))
}

fn task_correlation_id(conn: &Connection, task_id: &str) -> Result<String, CoreError> {
    conn.query_row(
        "SELECT correlation_id FROM tasks WHERE id = ?1",
        params![task_id],
        |row| row.get(0),
    )
    .map_err(|error| match error {
        rusqlite::Error::QueryReturnedNoRows => {
            CoreError::not_found("task", task_id, "Task not found.")
        }
        error => CoreError::runtime(format!("Could not read task correlation: {error}"), false),
    })
}

fn require_current_lease(
    attempt: &ExecutionAttempt,
    worker_id: &str,
    lease_generation: u64,
    now_ms: u64,
) -> Result<(), CoreError> {
    if attempt.status != ExecutionAttemptStatus::Running
        || attempt.lease_owner.as_deref() != Some(worker_id)
        || attempt.lease_generation != lease_generation
    {
        return Err(CoreError::conflict(
            "This worker no longer owns the execution lease.",
            None,
        ));
    }
    if attempt
        .lease_expires_at_ms
        .is_none_or(|expires_at| expires_at <= now_ms)
    {
        return Err(CoreError::conflict(
            "The execution lease has expired; claim the attempt again before writing.",
            None,
        ));
    }
    Ok(())
}

fn ensure_task_in_progress(conn: &Connection, task_id: &str) -> Result<String, CoreError> {
    let status_and_correlation: Option<(String, String)> = conn
        .query_row(
            "SELECT status, correlation_id FROM tasks WHERE id = ?1",
            params![task_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| {
            CoreError::runtime(format!("Could not check execution task: {error}"), false)
        })?;
    let (status, correlation_id) = status_and_correlation
        .ok_or_else(|| CoreError::not_found("task", task_id, "Task not found."))?;
    if status != "in_progress" {
        return Err(CoreError::conflict(
            "Execution attempts require an in-progress task.",
            None,
        ));
    }
    Ok(correlation_id)
}

fn validate_lease_for_write(
    conn: &Connection,
    attempt: &ExecutionAttempt,
    worker_id: &str,
    lease_generation: u64,
    now_ms: u64,
) -> Result<(), CoreError> {
    require_current_lease(attempt, worker_id, lease_generation, now_ms)?;
    ensure_task_in_progress(conn, &attempt.task_id)?;
    Ok(())
}

fn operation_result<T>(
    value: T,
    committed_seq: u64,
    event: Option<DomainEventEnvelope>,
) -> ExecutionOperation<T> {
    ExecutionOperation {
        value,
        committed_seq,
        event,
        additional_events: Vec::new(),
    }
}

pub(crate) fn enqueue_attempt_in_transaction(
    tx: &Transaction<'_>,
    operation_id: &str,
    task_id: &str,
    now_ms: u64,
) -> Result<(ExecutionAttempt, DomainEventEnvelope), CoreError> {
    let correlation_id = ensure_task_in_progress(tx, task_id)?;
    let active_attempt: bool = tx
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM task_execution_attempts
                WHERE task_id = ?1 AND status IN (
                    'queued', 'running', 'awaiting_approval', 'awaiting_children'
                )
            )",
            params![task_id],
            |row| row.get(0),
        )
        .map_err(|error| {
            CoreError::runtime(format!("Could not check active execution: {error}"), false)
        })?;
    if active_attempt {
        return Err(CoreError::conflict(
            "This task already has an active execution attempt.",
            None,
        ));
    }
    let previous_attempt: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(attempt_number), 0)
             FROM task_execution_attempts WHERE task_id = ?1",
            params![task_id],
            |row| row.get(0),
        )
        .map_err(|error| {
            CoreError::runtime(format!("Could not count task attempts: {error}"), false)
        })?;
    let next_attempt = previous_attempt.checked_add(1).ok_or_else(|| {
        CoreError::conflict("The task has reached its execution attempt limit.", None)
    })?;
    let attempt_number = u32::try_from(next_attempt).map_err(|_| {
        CoreError::conflict("The task has reached its execution attempt limit.", None)
    })?;
    let attempt_id = uuid::Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO task_execution_attempts
            (id, task_id, attempt_number, status, lease_generation,
             available_at_ms, checkpoint_revision, created_at_ms, updated_at_ms)
         VALUES (?1, ?2, ?3, 'queued', 0, ?4, 0, ?4, ?4)",
        params![attempt_id, task_id, attempt_number as i64, now_ms as i64],
    )
    .map_err(|error| {
        CoreError::runtime(format!("Could not queue execution attempt: {error}"), false)
    })?;
    let event = append_event_to_connection_with_metadata(
        tx,
        DomainEvent::ExecutionAttemptQueued {
            attempt_id: attempt_id.clone(),
            task_id: task_id.to_owned(),
            attempt_number,
        },
        now_ms,
        Some(&correlation_id),
        Some(operation_id),
    )?;
    let attempt = require_attempt(tx, &attempt_id)?;
    Ok((attempt, event))
}

impl Storage {
    pub fn enqueue_execution_attempt(
        &self,
        operation_id: &str,
        task_id: &str,
        now_ms: u64,
    ) -> Result<ExecutionOperation<ExecutionAttempt>, CoreError> {
        validate_operation_id(operation_id)?;
        validate_timestamp(now_ms)?;
        let request_hash = operation_hash("enqueue_attempt", &task_id)?;
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not start execution enqueue: {error}"), false)
                })?;
            if let Some((receipt, committed_seq)) =
                load_operation_receipt(&tx, operation_id, &request_hash)?
            {
                let attempt_id = receipt.attempt_id.ok_or_else(|| {
                    CoreError::runtime("Execution enqueue receipt has no attempt ID.", false)
                })?;
                let attempt = require_attempt(&tx, &attempt_id)?;
                tx.commit().map_err(|error| {
                    CoreError::runtime(format!("Could not finish enqueue replay: {error}"), false)
                })?;
                return Ok(operation_result(attempt, committed_seq, None));
            }

            let (attempt, event) =
                enqueue_attempt_in_transaction(&tx, operation_id, task_id, now_ms)?;
            let receipt = ExecutionOperationReceipt {
                attempt_id: Some(attempt.id.clone()),
                lease_generation: 0,
                checkpoint_revision: 0,
            };
            save_operation_receipt(
                &tx,
                operation_id,
                &request_hash,
                &receipt,
                event.seq,
                now_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(
                    format!("Could not commit execution enqueue: {error}"),
                    false,
                )
            })?;
            Ok(operation_result(attempt, event.seq, Some(event)))
        })
    }

    pub fn claim_next_execution(
        &self,
        operation_id: &str,
        worker_id: &str,
        now_ms: u64,
        lease_duration_ms: u64,
    ) -> Result<ExecutionOperation<Option<ExecutionAttempt>>, CoreError> {
        validate_operation_id(operation_id)?;
        validate_worker_id(worker_id)?;
        let expires_at = lease_expiry(now_ms, lease_duration_ms)?;
        let request_hash = operation_hash("claim_next", &(worker_id, lease_duration_ms))?;
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not start execution claim: {error}"), false)
                })?;
            if let Some((receipt, committed_seq)) =
                load_operation_receipt(&tx, operation_id, &request_hash)?
            {
                let attempt = match receipt.attempt_id {
                    None => None,
                    Some(attempt_id) => {
                        let attempt = require_attempt(&tx, &attempt_id)?;
                        if attempt.status != ExecutionAttemptStatus::Running
                            || attempt.lease_owner.as_deref() != Some(worker_id)
                            || attempt.lease_generation != receipt.lease_generation
                            || attempt
                                .lease_expires_at_ms
                                .is_none_or(|expiry| expiry <= now_ms)
                        {
                            return Err(CoreError::conflict(
                                "The execution claim was superseded or expired; request a new claim.",
                                None,
                            ));
                        }
                        Some(attempt)
                    }
                };
                tx.commit().map_err(|error| {
                    CoreError::runtime(format!("Could not finish claim replay: {error}"), false)
                })?;
                return Ok(operation_result(attempt, committed_seq, None));
            }

            let candidate: Option<(String, String, i64)> = tx
                .query_row(
                    "SELECT attempt.id, attempt.task_id, attempt.lease_generation
                     FROM task_execution_attempts attempt
                     JOIN tasks task ON task.id = attempt.task_id
                     WHERE task.status = 'in_progress'
                       AND (
                           (attempt.status = 'queued' AND attempt.available_at_ms <= ?1)
                           OR (attempt.status = 'running' AND attempt.lease_expires_at_ms <= ?1)
                       )
                       -- Requests that share a folder take turns, oldest first.
                       AND NOT EXISTS (
                           SELECT 1 FROM tasks earlier
                           JOIN tasks own ON own.id = COALESCE(task.parent_task_id, task.id)
                           JOIN project_workspaces shared ON shared.project_id = task.project_id
                           WHERE earlier.project_id = task.project_id
                             AND earlier.parent_task_id IS NULL
                             AND earlier.status = 'in_progress'
                             AND (earlier.created_at_ms, earlier.rowid) < (own.created_at_ms, own.rowid)
                       )
                     ORDER BY attempt.created_at_ms, attempt.id
                     LIMIT 1",
                    params![now_ms as i64],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()
                .map_err(|error| {
                    CoreError::runtime(format!("Could not find claimable execution: {error}"), false)
                })?;
            let Some((attempt_id, task_id, old_generation)) = candidate else {
                let committed_seq = current_sequence(&tx)?;
                let receipt = ExecutionOperationReceipt {
                    attempt_id: None,
                    lease_generation: 0,
                    checkpoint_revision: 0,
                };
                save_operation_receipt(
                    &tx,
                    operation_id,
                    &request_hash,
                    &receipt,
                    committed_seq,
                    now_ms,
                )?;
                tx.commit().map_err(|error| {
                    CoreError::runtime(format!("Could not commit empty claim: {error}"), false)
                })?;
                return Ok(operation_result(None, committed_seq, None));
            };
            let old_attempt = require_attempt(&tx, &attempt_id)?;
            let new_generation = u64::try_from(old_generation)
                .ok()
                .and_then(|generation| generation.checked_add(1))
                .filter(|generation| *generation <= i64::MAX as u64)
                .ok_or_else(|| CoreError::conflict("Execution lease generation is exhausted.", None))?;
            let reclaimed = old_attempt.status == ExecutionAttemptStatus::Running;
            tx.execute(
                "UPDATE task_execution_attempts
                 SET status = 'running', lease_owner = ?1, lease_generation = ?2,
                     lease_expires_at_ms = ?3, updated_at_ms = ?4
                 WHERE id = ?5",
                params![
                    worker_id,
                    new_generation as i64,
                    expires_at as i64,
                    now_ms as i64,
                    attempt_id
                ],
            )
            .map_err(|error| {
                CoreError::runtime(format!("Could not claim execution attempt: {error}"), false)
            })?;
            let correlation_id = task_correlation_id(&tx, &task_id)?;
            let event = append_event_to_connection_with_metadata(
                &tx,
                DomainEvent::ExecutionClaimed {
                    attempt_id: attempt_id.clone(),
                    task_id,
                    worker_id: worker_id.to_owned(),
                    lease_generation: new_generation,
                    lease_expires_at_ms: expires_at,
                    reclaimed,
                },
                now_ms,
                Some(&correlation_id),
                Some(operation_id),
            )?;
            let attempt = require_attempt(&tx, &attempt_id)?;
            let receipt = ExecutionOperationReceipt {
                attempt_id: Some(attempt_id),
                lease_generation: new_generation,
                checkpoint_revision: attempt.checkpoint_revision,
            };
            save_operation_receipt(
                &tx,
                operation_id,
                &request_hash,
                &receipt,
                event.seq,
                now_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(format!("Could not commit execution claim: {error}"), false)
            })?;
            Ok(operation_result(Some(attempt), event.seq, Some(event)))
        })
    }

    pub fn renew_execution_lease(
        &self,
        operation_id: &str,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
        now_ms: u64,
        lease_duration_ms: u64,
    ) -> Result<ExecutionOperation<ExecutionAttempt>, CoreError> {
        validate_operation_id(operation_id)?;
        validate_worker_id(worker_id)?;
        validate_timestamp(now_ms)?;
        let requested_expiry = lease_expiry(now_ms, lease_duration_ms)?;
        let request_hash = operation_hash(
            "renew_lease",
            &(attempt_id, worker_id, lease_generation, lease_duration_ms),
        )?;
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not start lease renewal: {error}"), false)
                })?;
            if let Some((receipt, committed_seq)) =
                load_operation_receipt(&tx, operation_id, &request_hash)?
            {
                let attempt_id = receipt
                    .attempt_id
                    .ok_or_else(|| CoreError::runtime("Lease receipt has no attempt ID.", false))?;
                let attempt = require_attempt(&tx, &attempt_id)?;
                if attempt.lease_generation != receipt.lease_generation
                    || attempt.lease_owner.as_deref() != Some(worker_id)
                    || attempt.status != ExecutionAttemptStatus::Running
                    || attempt
                        .lease_expires_at_ms
                        .is_none_or(|expiry| expiry <= now_ms)
                {
                    return Err(CoreError::conflict(
                        "The renewed lease is no longer current.",
                        None,
                    ));
                }
                ensure_task_in_progress(&tx, &attempt.task_id)?;
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not finish lease renewal replay: {error}"),
                        false,
                    )
                })?;
                return Ok(operation_result(attempt, committed_seq, None));
            }
            let attempt = require_attempt(&tx, attempt_id)?;
            validate_lease_for_write(&tx, &attempt, worker_id, lease_generation, now_ms)?;
            let previous_expiry = attempt.lease_expires_at_ms.unwrap_or(0);
            let expires_at = previous_expiry.max(requested_expiry);
            if expires_at == previous_expiry {
                let committed_seq = current_sequence(&tx)?;
                let receipt = ExecutionOperationReceipt {
                    attempt_id: Some(attempt_id.to_owned()),
                    lease_generation,
                    checkpoint_revision: attempt.checkpoint_revision,
                };
                save_operation_receipt(
                    &tx,
                    operation_id,
                    &request_hash,
                    &receipt,
                    committed_seq,
                    now_ms,
                )?;
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not commit no-op lease renewal: {error}"),
                        false,
                    )
                })?;
                return Ok(operation_result(attempt, committed_seq, None));
            }
            tx.execute(
                "UPDATE task_execution_attempts
                 SET lease_expires_at_ms = ?1, updated_at_ms = ?2 WHERE id = ?3",
                params![expires_at as i64, now_ms as i64, attempt_id],
            )
            .map_err(|error| {
                CoreError::runtime(format!("Could not renew execution lease: {error}"), false)
            })?;
            let event = append_event_to_connection_with_metadata(
                &tx,
                DomainEvent::ExecutionLeaseRenewed {
                    attempt_id: attempt_id.to_owned(),
                    lease_generation,
                    lease_expires_at_ms: expires_at,
                },
                now_ms,
                Some(&task_correlation_id(&tx, &attempt.task_id)?),
                Some(operation_id),
            )?;
            let attempt = require_attempt(&tx, attempt_id)?;
            let receipt = ExecutionOperationReceipt {
                attempt_id: Some(attempt_id.to_owned()),
                lease_generation,
                checkpoint_revision: attempt.checkpoint_revision,
            };
            save_operation_receipt(
                &tx,
                operation_id,
                &request_hash,
                &receipt,
                event.seq,
                now_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(format!("Could not commit lease renewal: {error}"), false)
            })?;
            Ok(operation_result(attempt, event.seq, Some(event)))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_execution_checkpoint(
        &self,
        operation_id: &str,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
        expected_revision: u64,
        checkpoint: &Value,
        now_ms: u64,
    ) -> Result<ExecutionOperation<ExecutionAttempt>, CoreError> {
        validate_operation_id(operation_id)?;
        validate_worker_id(worker_id)?;
        validate_timestamp(now_ms)?;
        let checkpoint_json = serde_json::to_string(checkpoint).map_err(|error| {
            CoreError::runtime(
                format!("Could not encode execution checkpoint: {error}"),
                false,
            )
        })?;
        if checkpoint_json.len() > MAX_EXECUTION_CHECKPOINT_BYTES {
            return Err(CoreError::validation(
                Some("checkpoint"),
                format!(
                    "Execution checkpoints must be at most {MAX_EXECUTION_CHECKPOINT_BYTES} bytes."
                ),
            ));
        }
        if contains_probable_secret(&checkpoint_json) {
            return Err(CoreError::validation(
                Some("checkpoint"),
                "Checkpoint appears to contain a secret value; persist a credential reference instead.",
            ));
        }
        let request_hash = operation_hash(
            "save_checkpoint",
            &(
                attempt_id,
                worker_id,
                lease_generation,
                expected_revision,
                checkpoint,
            ),
        )?;
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not start checkpoint save: {error}"), false)
                })?;
            if let Some((receipt, committed_seq)) =
                load_operation_receipt(&tx, operation_id, &request_hash)?
            {
                let receipt_attempt_id = receipt.attempt_id.ok_or_else(|| {
                    CoreError::runtime("Checkpoint receipt has no attempt ID.", false)
                })?;
                let attempt = require_attempt(&tx, &receipt_attempt_id)?;
                if attempt.lease_generation != receipt.lease_generation
                    || attempt.checkpoint_revision < receipt.checkpoint_revision
                {
                    return Err(CoreError::conflict(
                        "The checkpoint operation has been superseded.",
                        Some(attempt.checkpoint_revision),
                    ));
                }
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not finish checkpoint replay: {error}"),
                        false,
                    )
                })?;
                return Ok(operation_result(attempt, committed_seq, None));
            }
            let attempt = require_attempt(&tx, attempt_id)?;
            validate_lease_for_write(&tx, &attempt, worker_id, lease_generation, now_ms)?;
            if attempt.checkpoint_revision != expected_revision {
                return Err(CoreError::conflict(
                    "The execution checkpoint changed before this update.",
                    Some(attempt.checkpoint_revision),
                ));
            }
            let checkpoint_revision = expected_revision.checked_add(1).ok_or_else(|| {
                CoreError::conflict("Execution checkpoint revision is exhausted.", None)
            })?;
            if checkpoint_revision > i64::MAX as u64 {
                return Err(CoreError::conflict(
                    "Execution checkpoint revision is exhausted.",
                    None,
                ));
            }
            tx.execute(
                "UPDATE task_execution_attempts
                 SET checkpoint_json = ?1, checkpoint_revision = ?2, updated_at_ms = ?3
                 WHERE id = ?4",
                params![
                    checkpoint_json,
                    checkpoint_revision as i64,
                    now_ms as i64,
                    attempt_id
                ],
            )
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not save execution checkpoint: {error}"),
                    false,
                )
            })?;
            let event = append_event_to_connection_with_metadata(
                &tx,
                DomainEvent::ExecutionCheckpointSaved {
                    attempt_id: attempt_id.to_owned(),
                    checkpoint_revision,
                },
                now_ms,
                Some(&task_correlation_id(&tx, &attempt.task_id)?),
                Some(operation_id),
            )?;
            let attempt = require_attempt(&tx, attempt_id)?;
            let receipt = ExecutionOperationReceipt {
                attempt_id: Some(attempt_id.to_owned()),
                lease_generation,
                checkpoint_revision,
            };
            save_operation_receipt(
                &tx,
                operation_id,
                &request_hash,
                &receipt,
                event.seq,
                now_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(format!("Could not commit checkpoint: {error}"), false)
            })?;
            Ok(operation_result(attempt, event.seq, Some(event)))
        })
    }

    pub fn finish_execution_attempt(
        &self,
        operation_id: &str,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
        status: ExecutionAttemptStatus,
        now_ms: u64,
    ) -> Result<ExecutionOperation<ExecutionAttempt>, CoreError> {
        validate_operation_id(operation_id)?;
        validate_worker_id(worker_id)?;
        validate_timestamp(now_ms)?;
        if !matches!(
            status,
            ExecutionAttemptStatus::Succeeded | ExecutionAttemptStatus::Failed
        ) {
            return Err(CoreError::validation(
                Some("status"),
                "An execution attempt can only finish as succeeded or failed.",
            ));
        }
        let request_hash = operation_hash(
            "finish_attempt",
            &(attempt_id, worker_id, lease_generation, status),
        )?;
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not start attempt completion: {error}"),
                        false,
                    )
                })?;
            if let Some((receipt, committed_seq)) =
                load_operation_receipt(&tx, operation_id, &request_hash)?
            {
                let receipt_attempt_id = receipt.attempt_id.ok_or_else(|| {
                    CoreError::runtime("Completion receipt has no attempt ID.", false)
                })?;
                let attempt = require_attempt(&tx, &receipt_attempt_id)?;
                if attempt.status != status || attempt.lease_generation != receipt.lease_generation
                {
                    return Err(CoreError::conflict(
                        "The execution completion was superseded.",
                        None,
                    ));
                }
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not finish completion replay: {error}"),
                        false,
                    )
                })?;
                return Ok(operation_result(attempt, committed_seq, None));
            }
            let attempt = require_attempt(&tx, attempt_id)?;
            validate_lease_for_write(&tx, &attempt, worker_id, lease_generation, now_ms)?;
            tx.execute(
                "UPDATE task_execution_attempts
                 SET status = ?1, lease_owner = NULL, lease_expires_at_ms = NULL,
                     updated_at_ms = ?2, finished_at_ms = ?2
                 WHERE id = ?3",
                params![status_string(status), now_ms as i64, attempt_id],
            )
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not finish execution attempt: {error}"),
                    false,
                )
            })?;
            let event = append_event_to_connection_with_metadata(
                &tx,
                DomainEvent::ExecutionAttemptFinished {
                    attempt_id: attempt_id.to_owned(),
                    task_id: attempt.task_id.clone(),
                    status,
                },
                now_ms,
                Some(&task_correlation_id(&tx, &attempt.task_id)?),
                Some(operation_id),
            )?;
            let task_events = if matches!(
                status,
                ExecutionAttemptStatus::Succeeded | ExecutionAttemptStatus::Failed
            ) {
                set_task_status_and_dispatch_ready_children(
                    &tx,
                    operation_id,
                    &attempt.task_id,
                    if status == ExecutionAttemptStatus::Succeeded {
                        TaskStatus::Succeeded
                    } else {
                        TaskStatus::Failed
                    },
                    now_ms,
                )?
            } else {
                Vec::new()
            };
            let committed_seq = task_events
                .last()
                .map(|task_event| task_event.seq)
                .unwrap_or(event.seq);
            let attempt = require_attempt(&tx, attempt_id)?;
            let receipt = ExecutionOperationReceipt {
                attempt_id: Some(attempt_id.to_owned()),
                lease_generation,
                checkpoint_revision: attempt.checkpoint_revision,
            };
            save_operation_receipt(
                &tx,
                operation_id,
                &request_hash,
                &receipt,
                committed_seq,
                now_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(
                    format!("Could not commit attempt completion: {error}"),
                    false,
                )
            })?;
            let mut operation = operation_result(attempt, committed_seq, Some(event));
            operation.additional_events = task_events;
            Ok(operation)
        })
    }

    pub fn retry_execution_attempt(
        &self,
        operation_id: &str,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
        now_ms: u64,
    ) -> Result<ExecutionOperation<ExecutionAttempt>, CoreError> {
        validate_operation_id(operation_id)?;
        validate_worker_id(worker_id)?;
        validate_timestamp(now_ms)?;
        let request_hash =
            operation_hash("retry_attempt", &(attempt_id, worker_id, lease_generation))?;
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not start execution retry: {error}"), false)
                })?;
            if let Some((receipt, committed_seq)) =
                load_operation_receipt(&tx, operation_id, &request_hash)?
            {
                let receipt_attempt_id = receipt
                    .attempt_id
                    .ok_or_else(|| CoreError::runtime("Retry receipt has no attempt ID.", false))?;
                let attempt = require_attempt(&tx, &receipt_attempt_id)?;
                if attempt.status != ExecutionAttemptStatus::Failed
                    || attempt.lease_generation != receipt.lease_generation
                {
                    return Err(CoreError::conflict(
                        "The execution retry was superseded.",
                        None,
                    ));
                }
                tx.commit().map_err(|error| {
                    CoreError::runtime(format!("Could not finish retry replay: {error}"), false)
                })?;
                return Ok(operation_result(attempt, committed_seq, None));
            }

            let attempt = require_attempt(&tx, attempt_id)?;
            validate_lease_for_write(&tx, &attempt, worker_id, lease_generation, now_ms)?;
            tx.execute(
                "UPDATE task_execution_attempts
                 SET status = 'failed', lease_owner = NULL, lease_expires_at_ms = NULL,
                     updated_at_ms = ?1, finished_at_ms = ?1
                 WHERE id = ?2",
                params![now_ms as i64, attempt_id],
            )
            .map_err(|error| {
                CoreError::runtime(format!("Could not fail execution attempt: {error}"), false)
            })?;
            let correlation_id = task_correlation_id(&tx, &attempt.task_id)?;
            let finished_event = append_event_to_connection_with_metadata(
                &tx,
                DomainEvent::ExecutionAttemptFinished {
                    attempt_id: attempt_id.to_owned(),
                    task_id: attempt.task_id.clone(),
                    status: ExecutionAttemptStatus::Failed,
                },
                now_ms,
                Some(&correlation_id),
                Some(operation_id),
            )?;
            let (committed_event, mut task_events) = if attempt.attempt_number
                < MAX_EXECUTION_ATTEMPTS
            {
                let exponent = attempt.attempt_number.saturating_sub(1).min(31);
                let delay_ms = RETRY_BASE_DELAY_MS
                    .checked_shl(exponent)
                    .unwrap_or(RETRY_MAX_DELAY_MS)
                    .min(RETRY_MAX_DELAY_MS);
                let available_at_ms = now_ms
                    .checked_add(delay_ms)
                    .filter(|value| *value <= i64::MAX as u64)
                    .ok_or_else(|| {
                        CoreError::validation(
                            Some("now_ms"),
                            "The retry due time exceeds the supported timestamp range.",
                        )
                    })?;
                let (queued, queued_event) =
                    enqueue_attempt_in_transaction(&tx, operation_id, &attempt.task_id, now_ms)?;
                tx.execute(
                    "UPDATE task_execution_attempts SET available_at_ms = ?1 WHERE id = ?2",
                    params![available_at_ms as i64, queued.id],
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not schedule execution retry: {error}"),
                        false,
                    )
                })?;
                (queued_event, Vec::new())
            } else {
                let task_events = set_task_status_and_dispatch_ready_children(
                    &tx,
                    operation_id,
                    &attempt.task_id,
                    TaskStatus::Failed,
                    now_ms,
                )?;
                let event = task_events
                    .last()
                    .cloned()
                    .unwrap_or_else(|| finished_event.clone());
                (event, task_events)
            };
            let committed_seq = committed_event.seq.max(finished_event.seq);
            let failed_attempt = require_attempt(&tx, attempt_id)?;
            let receipt = ExecutionOperationReceipt {
                attempt_id: Some(attempt_id.to_owned()),
                lease_generation,
                checkpoint_revision: failed_attempt.checkpoint_revision,
            };
            save_operation_receipt(
                &tx,
                operation_id,
                &request_hash,
                &receipt,
                committed_seq,
                now_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(format!("Could not commit execution retry: {error}"), false)
            })?;
            let mut operation =
                operation_result(failed_attempt, committed_seq, Some(committed_event));
            operation.additional_events.push(finished_event);
            operation.additional_events.append(&mut task_events);
            operation
                .additional_events
                .retain(|event| event.seq != operation.committed_seq);
            Ok(operation)
        })
    }

    pub fn await_execution_approval(
        &self,
        operation_id: &str,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
        request_id: &str,
        now_ms: u64,
    ) -> Result<ExecutionOperation<ExecutionAttempt>, CoreError> {
        validate_operation_id(operation_id)?;
        validate_worker_id(worker_id)?;
        validate_timestamp(now_ms)?;
        if request_id.trim().is_empty() {
            return Err(CoreError::validation(
                Some("request_id"),
                "An approval request ID is required.",
            ));
        }
        let request_hash = operation_hash(
            "await_approval",
            &(attempt_id, worker_id, lease_generation, request_id),
        )?;
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not start approval wait: {error}"), false)
                })?;
            if let Some((receipt, committed_seq)) =
                load_operation_receipt(&tx, operation_id, &request_hash)?
            {
                let id = receipt.attempt_id.ok_or_else(|| {
                    CoreError::runtime("Approval wait receipt has no attempt ID.", false)
                })?;
                let attempt = require_attempt(&tx, &id)?;
                if attempt.status != ExecutionAttemptStatus::AwaitingApproval
                    || attempt.approval_request_id.as_deref() != Some(request_id)
                {
                    return Err(CoreError::conflict(
                        "The execution approval wait was superseded.",
                        None,
                    ));
                }
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not finish approval wait replay: {error}"),
                        false,
                    )
                })?;
                return Ok(operation_result(attempt, committed_seq, None));
            }
            let attempt = require_attempt(&tx, attempt_id)?;
            validate_lease_for_write(&tx, &attempt, worker_id, lease_generation, now_ms)?;
            let linked_request: bool = tx
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM approvals
                        WHERE request_id = ?1
                          AND execution_task_id = ?2
                          AND execution_attempt_id = ?3
                          AND status = 'pending'
                    )",
                    params![request_id, attempt.task_id, attempt_id],
                    |row| row.get(0),
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not validate task approval request: {error}"),
                        false,
                    )
                })?;
            if !linked_request {
                return Err(CoreError::conflict(
                    "The approval request is not linked to this execution attempt.",
                    None,
                ));
            }
            tx.execute(
                "UPDATE task_execution_attempts
                 SET status = 'awaiting_approval', lease_owner = NULL,
                     lease_expires_at_ms = NULL, approval_request_id = ?1, updated_at_ms = ?2
                 WHERE id = ?3",
                params![request_id, now_ms as i64, attempt_id],
            )
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not pause execution for approval: {error}"),
                    false,
                )
            })?;
            let event = append_event_to_connection_with_metadata(
                &tx,
                DomainEvent::ExecutionAttemptAwaitingApproval {
                    attempt_id: attempt_id.to_owned(),
                    task_id: attempt.task_id.clone(),
                    request_id: request_id.to_owned(),
                },
                now_ms,
                Some(&task_correlation_id(&tx, &attempt.task_id)?),
                Some(operation_id),
            )?;
            let attempt = require_attempt(&tx, attempt_id)?;
            let receipt = ExecutionOperationReceipt {
                attempt_id: Some(attempt_id.to_owned()),
                lease_generation,
                checkpoint_revision: attempt.checkpoint_revision,
            };
            save_operation_receipt(
                &tx,
                operation_id,
                &request_hash,
                &receipt,
                event.seq,
                now_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(format!("Could not commit approval wait: {error}"), false)
            })?;
            Ok(operation_result(attempt, event.seq, Some(event)))
        })
    }

    pub fn await_execution_children(
        &self,
        operation_id: &str,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
        child_task_id: &str,
        now_ms: u64,
    ) -> Result<ExecutionOperation<ExecutionAttempt>, CoreError> {
        validate_operation_id(operation_id)?;
        validate_worker_id(worker_id)?;
        validate_timestamp(now_ms)?;
        let request_hash = operation_hash(
            "await_children",
            &(attempt_id, worker_id, lease_generation, child_task_id),
        )?;
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not start child wait: {error}"), false)
                })?;
            if let Some((receipt, committed_seq)) =
                load_operation_receipt(&tx, operation_id, &request_hash)?
            {
                let id = receipt.attempt_id.ok_or_else(|| {
                    CoreError::runtime("Child wait receipt has no attempt ID.", false)
                })?;
                let attempt = require_attempt(&tx, &id)?;
                if attempt.status != ExecutionAttemptStatus::AwaitingChildren
                    && !(attempt.status == ExecutionAttemptStatus::Queued
                        && attempt.lease_generation == receipt.lease_generation)
                    && attempt.status != ExecutionAttemptStatus::Failed
                {
                    return Err(CoreError::conflict(
                        "The delegated execution wait was superseded.",
                        None,
                    ));
                }
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not finish child wait replay: {error}"),
                        false,
                    )
                })?;
                return Ok(operation_result(attempt, committed_seq, None));
            }
            let attempt = require_attempt(&tx, attempt_id)?;
            validate_lease_for_write(&tx, &attempt, worker_id, lease_generation, now_ms)?;
            let is_child: bool = tx
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM tasks
                        WHERE id = ?1 AND parent_task_id = ?2 AND project_id = (
                            SELECT project_id FROM tasks WHERE id = ?2
                        )
                    )",
                    params![child_task_id, attempt.task_id],
                    |row| row.get(0),
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not validate delegated child: {error}"),
                        false,
                    )
                })?;
            if !is_child {
                return Err(CoreError::conflict(
                    "The handed-off task is not a child of this execution task.",
                    None,
                ));
            }
            let failed_children: bool = tx
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM tasks
                        WHERE parent_task_id = ?1 AND status IN ('failed', 'cancelled')
                    )",
                    params![attempt.task_id],
                    |row| row.get(0),
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not check delegated task failures: {error}"),
                        false,
                    )
                })?;
            if failed_children {
                tx.execute(
                    "UPDATE task_execution_attempts
                     SET status = 'failed', lease_owner = NULL,
                         lease_expires_at_ms = NULL, updated_at_ms = ?1,
                         finished_at_ms = ?1
                     WHERE id = ?2",
                    params![now_ms as i64, attempt_id],
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not fail supervisor execution: {error}"),
                        false,
                    )
                })?;
                let failed_event = append_event_to_connection_with_metadata(
                    &tx,
                    DomainEvent::ExecutionAttemptFinished {
                        attempt_id: attempt_id.to_owned(),
                        task_id: attempt.task_id.clone(),
                        status: ExecutionAttemptStatus::Failed,
                    },
                    now_ms,
                    Some(&task_correlation_id(&tx, &attempt.task_id)?),
                    Some(operation_id),
                )?;
                let task_events = set_task_status_and_dispatch_ready_children(
                    &tx,
                    operation_id,
                    &attempt.task_id,
                    TaskStatus::Failed,
                    now_ms,
                )?;
                let committed_seq = task_events
                    .last()
                    .map(|event| event.seq)
                    .unwrap_or(failed_event.seq);
                let failed_attempt = require_attempt(&tx, attempt_id)?;
                let receipt = ExecutionOperationReceipt {
                    attempt_id: Some(attempt_id.to_owned()),
                    lease_generation,
                    checkpoint_revision: failed_attempt.checkpoint_revision,
                };
                save_operation_receipt(
                    &tx,
                    operation_id,
                    &request_hash,
                    &receipt,
                    committed_seq,
                    now_ms,
                )?;
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not commit failed delegated execution: {error}"),
                        false,
                    )
                })?;
                let mut operation =
                    operation_result(failed_attempt, committed_seq, Some(failed_event.clone()));
                operation.additional_events = task_events
                    .into_iter()
                    .filter(|event| event.seq != failed_event.seq)
                    .collect();
                return Ok(operation);
            }
            tx.execute(
                "UPDATE task_execution_attempts
                 SET status = 'awaiting_children', lease_owner = NULL,
                     lease_expires_at_ms = NULL, updated_at_ms = ?1
                 WHERE id = ?2",
                params![now_ms as i64, attempt_id],
            )
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not pause execution for child tasks: {error}"),
                    false,
                )
            })?;
            let event = append_event_to_connection_with_metadata(
                &tx,
                DomainEvent::ExecutionAttemptAwaitingChildren {
                    attempt_id: attempt_id.to_owned(),
                    task_id: attempt.task_id.clone(),
                    child_task_id: child_task_id.to_owned(),
                },
                now_ms,
                Some(&task_correlation_id(&tx, &attempt.task_id)?),
                Some(operation_id),
            )?;
            let resumed_event = resume_waiting_parent(&tx, operation_id, &attempt.task_id, now_ms)?;
            let committed_seq = resumed_event
                .as_ref()
                .map(|resumed| resumed.seq)
                .unwrap_or(event.seq);
            let attempt = require_attempt(&tx, attempt_id)?;
            let receipt = ExecutionOperationReceipt {
                attempt_id: Some(attempt_id.to_owned()),
                lease_generation,
                checkpoint_revision: attempt.checkpoint_revision,
            };
            save_operation_receipt(
                &tx,
                operation_id,
                &request_hash,
                &receipt,
                committed_seq,
                now_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(format!("Could not commit child wait: {error}"), false)
            })?;
            let mut operation = operation_result(attempt, committed_seq, Some(event));
            operation.additional_events = resumed_event.into_iter().collect();
            Ok(operation)
        })
    }

    pub fn resume_execution_after_approval(
        &self,
        operation_id: &str,
        attempt_id: &str,
        request_id: &str,
        decision: ApprovalDecision,
        now_ms: u64,
    ) -> Result<ExecutionOperation<ExecutionAttempt>, CoreError> {
        validate_operation_id(operation_id)?;
        validate_timestamp(now_ms)?;
        let request_hash = operation_hash(
            "resolve_execution_approval",
            &(attempt_id, request_id, decision),
        )?;
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not start execution approval resolution: {error}"),
                        false,
                    )
                })?;
            if let Some((receipt, committed_seq)) =
                load_operation_receipt(&tx, operation_id, &request_hash)?
            {
                let id = receipt.attempt_id.ok_or_else(|| {
                    CoreError::runtime("Approval resolution receipt has no attempt ID.", false)
                })?;
                let attempt = require_attempt(&tx, &id)?;
                let expected_status = if decision == ApprovalDecision::Decline {
                    ExecutionAttemptStatus::Failed
                } else {
                    ExecutionAttemptStatus::Queued
                };
                if attempt.status != expected_status {
                    return Err(CoreError::conflict(
                        "The execution approval resolution was superseded.",
                        None,
                    ));
                }
                tx.commit().map_err(|error| {
                    CoreError::runtime(
                        format!("Could not finish approval resolution replay: {error}"),
                        false,
                    )
                })?;
                return Ok(operation_result(attempt, committed_seq, None));
            }
            let attempt = require_attempt(&tx, attempt_id)?;
            if attempt.status != ExecutionAttemptStatus::AwaitingApproval
                || attempt.approval_request_id.as_deref() != Some(request_id)
            {
                return Err(CoreError::conflict(
                    "This execution is not waiting for that approval request.",
                    None,
                ));
            }
            let approval_status: Option<String> = tx
                .query_row(
                    "SELECT status FROM approvals
                     WHERE request_id = ?1 AND execution_attempt_id = ?2
                       AND execution_task_id = ?3",
                    params![request_id, attempt_id, attempt.task_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not verify execution approval decision: {error}"),
                        false,
                    )
                })?;
            let expected_approval_status = if decision == ApprovalDecision::Decline {
                "declined"
            } else {
                "accepted"
            };
            if approval_status.as_deref() != Some(expected_approval_status) {
                return Err(CoreError::conflict(
                    "The approval decision is not persisted for this execution.",
                    None,
                ));
            }
            let accepted = decision != ApprovalDecision::Decline;
            let next_status = if accepted { "queued" } else { "failed" };
            tx.execute(
                "UPDATE task_execution_attempts
                 SET status = ?1, available_at_ms = ?2, updated_at_ms = ?2,
                     finished_at_ms = CASE WHEN ?1 = 'failed' THEN ?2 ELSE NULL END
                 WHERE id = ?3",
                params![next_status, now_ms as i64, attempt_id],
            )
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not resume approved execution: {error}"),
                    false,
                )
            })?;
            let correlation_id = task_correlation_id(&tx, &attempt.task_id)?;
            let mut additional_events = Vec::new();
            let (event, committed_seq) = if accepted {
                let event = append_event_to_connection_with_metadata(
                    &tx,
                    DomainEvent::ExecutionAttemptResumed {
                        attempt_id: attempt_id.to_owned(),
                        task_id: attempt.task_id.clone(),
                        reason: "approval".into(),
                    },
                    now_ms,
                    Some(&correlation_id),
                    Some(operation_id),
                )?;
                (event.clone(), event.seq)
            } else {
                let failed_event = append_event_to_connection_with_metadata(
                    &tx,
                    DomainEvent::ExecutionAttemptFinished {
                        attempt_id: attempt_id.to_owned(),
                        task_id: attempt.task_id.clone(),
                        status: ExecutionAttemptStatus::Failed,
                    },
                    now_ms,
                    Some(&correlation_id),
                    Some(operation_id),
                )?;
                let task_events = set_task_status_and_dispatch_ready_children(
                    &tx,
                    operation_id,
                    &attempt.task_id,
                    TaskStatus::Failed,
                    now_ms,
                )?;
                let committed_seq = task_events
                    .last()
                    .map(|task_event| task_event.seq)
                    .unwrap_or(failed_event.seq);
                additional_events.push(failed_event.clone());
                additional_events.extend(task_events);
                (failed_event, committed_seq)
            };
            let attempt = require_attempt(&tx, attempt_id)?;
            let receipt = ExecutionOperationReceipt {
                attempt_id: Some(attempt_id.to_owned()),
                lease_generation: attempt.lease_generation,
                checkpoint_revision: attempt.checkpoint_revision,
            };
            save_operation_receipt(
                &tx,
                operation_id,
                &request_hash,
                &receipt,
                committed_seq,
                now_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(
                    format!("Could not commit execution approval resolution: {error}"),
                    false,
                )
            })?;
            let mut operation = operation_result(attempt, committed_seq, Some(event));
            operation.additional_events = additional_events;
            Ok(operation)
        })
    }

    pub fn recover_resolved_execution_approvals(
        &self,
        now_ms: u64,
    ) -> Result<Vec<DomainEventEnvelope>, CoreError> {
        validate_timestamp(now_ms)?;
        let resolved = self.with_conn(|conn| {
            let mut statement = conn
                .prepare(
                    "SELECT attempt.id, approval.request_id, approval.status
                     FROM task_execution_attempts attempt
                     JOIN approvals approval
                       ON approval.request_id = attempt.approval_request_id
                      AND approval.execution_attempt_id = attempt.id
                     WHERE attempt.status = 'awaiting_approval'
                       AND approval.status IN ('accepted', 'declined')
                     ORDER BY approval.resolved_at_ms, approval.request_id",
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not prepare resolved approval recovery: {error}"),
                        false,
                    )
                })?;
            let rows = statement
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not query resolved execution approvals: {error}"),
                        false,
                    )
                })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|error| {
                CoreError::runtime(
                    format!("Could not decode resolved execution approvals: {error}"),
                    false,
                )
            })
        })?;
        let mut events = Vec::new();
        for (attempt_id, request_id, status) in resolved {
            let decision = if status == "accepted" {
                ApprovalDecision::Accept
            } else {
                ApprovalDecision::Decline
            };
            let operation = self.resume_execution_after_approval(
                &format!("recover-approval-{attempt_id}"),
                &attempt_id,
                &request_id,
                decision,
                now_ms,
            )?;
            if let Some(event) = operation.event {
                events.push(event);
            }
            events.extend(operation.additional_events);
        }
        events.sort_by_key(|event| event.seq);
        Ok(events)
    }

    pub fn get_execution_attempt(
        &self,
        attempt_id: &str,
    ) -> Result<Option<ExecutionAttempt>, CoreError> {
        self.with_conn(|conn| load_attempt(conn, attempt_id))
    }

    pub fn list_execution_attempts(
        &self,
        task_id: &str,
    ) -> Result<Vec<ExecutionAttempt>, CoreError> {
        self.with_conn(|conn| {
            let task_exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM tasks WHERE id = ?1)",
                    params![task_id],
                    |row| row.get(0),
                )
                .map_err(|error| {
                    CoreError::runtime(format!("Could not verify execution task: {error}"), false)
                })?;
            if !task_exists {
                return Err(CoreError::not_found("task", task_id, "Task not found."));
            }
            let mut statement = conn
                .prepare(
                    "SELECT id, task_id, attempt_number, status, lease_owner, lease_generation,
                            lease_expires_at_ms, available_at_ms, approval_request_id,
                            checkpoint_json, checkpoint_revision, created_at_ms, updated_at_ms,
                            finished_at_ms
                     FROM task_execution_attempts WHERE task_id = ?1
                     ORDER BY attempt_number",
                )
                .map_err(|error| {
                    CoreError::runtime(format!("Could not list execution attempts: {error}"), false)
                })?;
            let attempts = statement
                .query_map(params![task_id], attempt_from_row)
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not query execution attempts: {error}"),
                        false,
                    )
                })?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not decode execution attempts: {error}"),
                        false,
                    )
                });
            attempts
        })
    }

    pub fn execution_events_for_attempt(
        &self,
        attempt_id: &str,
        limit: u32,
    ) -> Result<Vec<DomainEventEnvelope>, CoreError> {
        self.with_conn(|conn| {
            let attempt = load_attempt(conn, attempt_id)?.ok_or_else(|| {
                CoreError::not_found(
                    "execution_attempt",
                    attempt_id,
                    "Execution attempt not found.",
                )
            })?;
            let mut statement = conn
                .prepare(
                    "SELECT schema_version, event_id, correlation_id, causation_id,
                            seq, timestamp_ms, payload_json
                     FROM domain_events
                     WHERE correlation_id = ?1
                     ORDER BY seq ASC",
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not prepare execution event query: {error}"),
                        false,
                    )
                })?;
            let rows = statement
                .query_map(params![attempt.task_id], |row| {
                    Ok((
                        row.get::<_, i64>(0)? as u16,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, i64>(4)? as u64,
                        row.get::<_, i64>(5)? as u64,
                        row.get::<_, String>(6)?,
                    ))
                })
                .map_err(|error| {
                    CoreError::runtime(format!("Could not read execution events: {error}"), false)
                })?;
            let mut events = Vec::new();
            let limit = limit.clamp(1, 500) as usize;
            for row in rows {
                let (
                    schema_version,
                    event_id,
                    correlation_id,
                    causation_id,
                    seq,
                    timestamp_ms,
                    payload,
                ) = row.map_err(|error| {
                    CoreError::runtime(
                        format!("Could not decode execution event row: {error}"),
                        false,
                    )
                })?;
                let event: DomainEvent = match serde_json::from_str(&payload) {
                    Ok(event) => event,
                    Err(_) => continue,
                };
                let belongs_to_attempt = match &event {
                    DomainEvent::ExecutionAttemptQueued { attempt_id: id, .. }
                    | DomainEvent::ExecutionClaimed { attempt_id: id, .. }
                    | DomainEvent::ExecutionLeaseRenewed { attempt_id: id, .. }
                    | DomainEvent::ExecutionCheckpointSaved { attempt_id: id, .. }
                    | DomainEvent::ExecutionAttemptFinished { attempt_id: id, .. } => {
                        id == attempt_id
                    }
                    _ => false,
                };
                if belongs_to_attempt {
                    events.push(DomainEventEnvelope {
                        schema_version,
                        event_id: Some(event_id),
                        correlation_id,
                        causation_id,
                        seq,
                        timestamp_ms,
                        event,
                    });
                    if events.len() == limit {
                        break;
                    }
                }
            }
            Ok(events)
        })
    }
}
