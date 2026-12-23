use crate::database::Storage;
use crate::repo::append_event_to_connection_with_metadata;
use nomibot_core::*;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const MAX_EXECUTION_CHECKPOINT_BYTES: usize = 256 * 1024;
pub const MAX_EXECUTION_LEASE_MS: u64 = 60 * 60 * 1_000;

#[derive(Debug)]
pub struct ExecutionOperation<T> {
    pub value: T,
    pub committed_seq: u64,
    pub event: Option<DomainEventEnvelope>,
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
    let checkpoint_json: Option<String> = row.get(7)?;
    let checkpoint = checkpoint_json
        .map(|raw| {
            serde_json::from_str(&raw).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    7,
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
        checkpoint,
        checkpoint_revision: row.get::<_, i64>(8)? as u64,
        created_at_ms: row.get::<_, i64>(9)? as u64,
        updated_at_ms: row.get::<_, i64>(10)? as u64,
        finished_at_ms: row.get::<_, Option<i64>>(11)?.map(|value| value as u64),
    })
}

fn load_attempt(
    conn: &Connection,
    attempt_id: &str,
) -> Result<Option<ExecutionAttempt>, CoreError> {
    conn.query_row(
        "SELECT id, task_id, attempt_number, status, lease_owner, lease_generation,
                lease_expires_at_ms, checkpoint_json, checkpoint_revision,
                created_at_ms, updated_at_ms, finished_at_ms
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
        ExecutionAttemptStatus::Succeeded => "succeeded",
        ExecutionAttemptStatus::Failed => "failed",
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
    }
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

            let correlation_id = ensure_task_in_progress(&tx, task_id)?;
            let active_attempt: bool = tx
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM task_execution_attempts
                        WHERE task_id = ?1 AND status IN ('queued', 'running')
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
                     checkpoint_revision, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, 'queued', 0, 0, ?4, ?4)",
                params![attempt_id, task_id, attempt_number as i64, now_ms as i64],
            )
            .map_err(|error| {
                CoreError::runtime(format!("Could not queue execution attempt: {error}"), false)
            })?;
            let event = append_event_to_connection_with_metadata(
                &tx,
                DomainEvent::ExecutionAttemptQueued {
                    attempt_id: attempt_id.clone(),
                    task_id: task_id.to_owned(),
                    attempt_number,
                },
                now_ms,
                Some(&correlation_id),
                Some(operation_id),
            )?;
            let attempt = require_attempt(&tx, &attempt_id)?;
            let receipt = ExecutionOperationReceipt {
                attempt_id: Some(attempt_id),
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
                           attempt.status = 'queued'
                           OR (attempt.status = 'running' AND attempt.lease_expires_at_ms <= ?1)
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
                CoreError::runtime(
                    format!("Could not commit attempt completion: {error}"),
                    false,
                )
            })?;
            Ok(operation_result(attempt, event.seq, Some(event)))
        })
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
                            lease_expires_at_ms, checkpoint_json, checkpoint_revision,
                            created_at_ms, updated_at_ms, finished_at_ms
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
}
