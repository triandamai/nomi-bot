use crate::artifacts::{authorize_artifact_action, ensure_project_participant};
use crate::database::Storage;
use crate::repo::append_event_to_connection;
use nomibot_core::{
    ArtifactAction, ArtifactApproval, ArtifactApprovalDecision, ArtifactApprovalStatus, CoreError, DomainEvent,
    DomainEventEnvelope, ParticipantKind,
};
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};

fn approval_status_to_str(status: ArtifactApprovalStatus) -> &'static str {
    match status {
        ArtifactApprovalStatus::Pending => "pending",
        ArtifactApprovalStatus::Approved => "approved",
        ArtifactApprovalStatus::Rejected => "rejected",
    }
}

fn approval_from_row(row: &Row<'_>) -> rusqlite::Result<ArtifactApproval> {
    let requester_kind: String = row.get(4)?;
    let status: String = row.get(6)?;
    let requester_kind = match requester_kind.as_str() {
        "organization_member" => ParticipantKind::OrganizationMember,
        "agent" => ParticipantKind::Agent,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    let status = match status.as_str() {
        "pending" => ArtifactApprovalStatus::Pending,
        "approved" => ArtifactApprovalStatus::Approved,
        "rejected" => ArtifactApprovalStatus::Rejected,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    Ok(ArtifactApproval {
        id: row.get(0)?,
        artifact_id: row.get(1)?,
        version: row.get::<_, i64>(2)? as u64,
        requester_id: row.get(3)?,
        requester_kind,
        requested_at_ms: row.get::<_, i64>(5)? as u64,
        status,
        reviewer_id: row.get(7)?,
        decision_note: row.get(8)?,
        resolved_at_ms: row.get::<_, Option<i64>>(9)?.map(|value| value as u64),
    })
}

fn project_id_for_artifact(
    conn: &Connection,
    artifact_id: &str,
) -> Result<Option<String>, CoreError> {
    conn.query_row(
        "SELECT project_id FROM artifacts WHERE id = ?1",
        params![artifact_id],
        |row| row.get(0),
    )
    .optional()
    .map_err(|error| CoreError::runtime(format!("Could not read artifact project: {error}"), false))
}

impl Storage {
    pub fn request_artifact_approval(
        &self,
        artifact_id: &str,
        version: u64,
        requester_id: &str,
        requester_kind: ParticipantKind,
        timestamp_ms: u64,
    ) -> Result<ArtifactApproval, CoreError> {
        let (approval, _) = self.request_artifact_approval_with_event(
            artifact_id,
            version,
            requester_id,
            requester_kind,
            timestamp_ms,
        )?;
        Ok(approval)
    }

    pub fn request_artifact_approval_with_event(
        &self,
        artifact_id: &str,
        version: u64,
        requester_id: &str,
        requester_kind: ParticipantKind,
        timestamp_ms: u64,
    ) -> Result<(ArtifactApproval, DomainEventEnvelope), CoreError> {
        if artifact_id.trim().is_empty() || requester_id.trim().is_empty() || version == 0 {
            return Err(CoreError::validation(
                Some("artifact_id"),
                "Artifact, version, and requester are required.",
            ));
        }
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                CoreError::runtime(
                    format!("Could not begin artifact approval transaction: {error}"),
                    false,
                )
            })?;
            let project_id = project_id_for_artifact(&tx, artifact_id)?.ok_or_else(|| {
                CoreError::not_found("artifact", artifact_id, "Artifact does not exist.")
            })?;
            authorize_artifact_action(
                &tx,
                &project_id,
                requester_id,
                requester_kind,
                ArtifactAction::RequestReview,
            )?;
            let version_exists: bool = tx
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM artifact_versions
                        WHERE artifact_id = ?1 AND version_number = ?2
                    )",
                    params![artifact_id, version as i64],
                    |row| row.get(0),
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not verify artifact version: {error}"),
                        false,
                    )
                })?;
            if !version_exists {
                return Err(CoreError::not_found(
                    "artifact version",
                    format!("{artifact_id}@{version}"),
                    "Artifact version does not exist.",
                ));
            }
            let has_request: bool = tx
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM artifact_approvals
                        WHERE artifact_id = ?1 AND version_number = ?2
                    )",
                    params![artifact_id, version as i64],
                    |row| row.get(0),
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not check pending artifact approval: {error}"),
                        false,
                    )
                })?;
            if has_request {
                return Err(CoreError::conflict(
                    "This artifact version already has an approval request; create a new version to request another review.",
                    None,
                ));
            }

            let approval = ArtifactApproval {
                id: uuid::Uuid::new_v4().to_string(),
                artifact_id: artifact_id.to_owned(),
                version,
                requester_id: requester_id.to_owned(),
                requester_kind,
                requested_at_ms: timestamp_ms,
                status: ArtifactApprovalStatus::Pending,
                reviewer_id: None,
                decision_note: None,
                resolved_at_ms: None,
            };
            tx.execute(
                "INSERT INTO artifact_approvals
                 (id, artifact_id, version_number, requester_id, requester_kind, requested_at_ms,
                  status, reviewer_id, decision_note, resolved_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', NULL, NULL, NULL)",
                params![
                    approval.id,
                    approval.artifact_id,
                    approval.version as i64,
                    approval.requester_id,
                    participant_kind_to_str(approval.requester_kind),
                    approval.requested_at_ms as i64,
                ],
            )
            .map_err(|error| {
                CoreError::runtime(format!("Could not request artifact approval: {error}"), false)
            })?;
            let event = append_event_to_connection(
                &tx,
                DomainEvent::ArtifactApprovalRequested {
                    approval_id: approval.id.clone(),
                    artifact_id: approval.artifact_id.clone(),
                    version: approval.version,
                    requester_id: approval.requester_id.clone(),
                    requester_kind: approval.requester_kind,
                },
                timestamp_ms,
            )?;
            tx.commit().map_err(|error| {
                CoreError::runtime(format!("Could not commit artifact approval: {error}"), false)
            })?;
            Ok((approval, event))
        })
    }

    pub fn resolve_artifact_approval(
        &self,
        approval_id: &str,
        reviewer_id: &str,
        reviewer_kind: ParticipantKind,
        decision: ArtifactApprovalDecision,
        note: Option<String>,
        timestamp_ms: u64,
    ) -> Result<ArtifactApproval, CoreError> {
        let (approval, _) = self.resolve_artifact_approval_with_event(
            approval_id,
            reviewer_id,
            reviewer_kind,
            decision,
            note,
            timestamp_ms,
        )?;
        Ok(approval)
    }

    pub fn resolve_artifact_approval_with_event(
        &self,
        approval_id: &str,
        reviewer_id: &str,
        reviewer_kind: ParticipantKind,
        decision: ArtifactApprovalDecision,
        note: Option<String>,
        timestamp_ms: u64,
    ) -> Result<(ArtifactApproval, DomainEventEnvelope), CoreError> {
        if approval_id.trim().is_empty() || reviewer_id.trim().is_empty() {
            return Err(CoreError::validation(
                Some("reviewer_id"),
                "Approval and reviewer are required.",
            ));
        }
        if reviewer_kind != ParticipantKind::OrganizationMember {
            return Err(CoreError::permission_denied(
                "Artifact approvals must be resolved by a human project member.",
            ));
        }
        let note = note
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if note
            .as_ref()
            .is_some_and(|value| value.chars().count() > 2_000)
        {
            return Err(CoreError::validation(
                Some("note"),
                "Artifact approval notes must be 2,000 characters or fewer.",
            ));
        }
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not begin artifact approval transaction: {error}"),
                        false,
                    )
                })?;
            let project_id: Option<String> = tx
                .query_row(
                    "SELECT a.project_id
                     FROM artifact_approvals aa
                     JOIN artifacts a ON a.id = aa.artifact_id
                     WHERE aa.id = ?1",
                    params![approval_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not read artifact approval project: {error}"),
                        false,
                    )
                })?;
            let project_id = project_id.ok_or_else(|| {
                CoreError::not_found(
                    "artifact approval",
                    approval_id,
                    "Artifact approval does not exist.",
                )
            })?;
            authorize_artifact_action(
                &tx,
                &project_id,
                reviewer_id,
                reviewer_kind,
                ArtifactAction::Approve,
            )?;
            let mut approval = tx
                .query_row(
                    "SELECT id, artifact_id, version_number, requester_id, requester_kind,
                            requested_at_ms, status, reviewer_id, decision_note, resolved_at_ms
                     FROM artifact_approvals WHERE id = ?1",
                    params![approval_id],
                    approval_from_row,
                )
                .map_err(|error| {
                    CoreError::runtime(format!("Could not read artifact approval: {error}"), false)
                })?;
            if approval.status != ArtifactApprovalStatus::Pending {
                return Err(CoreError::conflict(
                    "This artifact approval has already been resolved.",
                    None,
                ));
            }
            if approval.requester_kind == ParticipantKind::OrganizationMember
                && approval.requester_id == reviewer_id
            {
                return Err(CoreError::permission_denied(
                    "The person who requested approval cannot approve their own request.",
                ));
            }
            let status = match decision {
                ArtifactApprovalDecision::Approve => ArtifactApprovalStatus::Approved,
                ArtifactApprovalDecision::Reject => ArtifactApprovalStatus::Rejected,
            };
            let changed = tx
                .execute(
                    "UPDATE artifact_approvals
                 SET status = ?2, reviewer_id = ?3, decision_note = ?4, resolved_at_ms = ?5
                 WHERE id = ?1 AND status = 'pending'",
                    params![
                        approval_id,
                        approval_status_to_str(status),
                        reviewer_id,
                        note,
                        timestamp_ms as i64,
                    ],
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not resolve artifact approval: {error}"),
                        false,
                    )
                })?;
            if changed != 1 {
                return Err(CoreError::conflict(
                    "This artifact approval has already been resolved.",
                    None,
                ));
            }
            let event = append_event_to_connection(
                &tx,
                DomainEvent::ArtifactApprovalResolved {
                    approval_id: approval.id.clone(),
                    artifact_id: approval.artifact_id.clone(),
                    version: approval.version,
                    reviewer_id: reviewer_id.to_owned(),
                    decision,
                },
                timestamp_ms,
            )?;
            approval.status = status;
            approval.reviewer_id = Some(reviewer_id.to_owned());
            approval.decision_note = note;
            approval.resolved_at_ms = Some(timestamp_ms);
            tx.commit().map_err(|error| {
                CoreError::runtime(
                    format!("Could not commit artifact approval: {error}"),
                    false,
                )
            })?;
            Ok((approval, event))
        })
    }

    pub fn get_artifact_approval(
        &self,
        approval_id: &str,
        participant_id: &str,
        participant_kind: ParticipantKind,
    ) -> Result<Option<ArtifactApproval>, CoreError> {
        self.with_conn(|conn| {
            let project_id: Option<String> = conn
                .query_row(
                    "SELECT a.project_id
                     FROM artifact_approvals aa
                     JOIN artifacts a ON a.id = aa.artifact_id
                     WHERE aa.id = ?1",
                    params![approval_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not read artifact approval project: {error}"),
                        false,
                    )
                })?;
            let Some(project_id) = project_id else {
                return Ok(None);
            };
            ensure_project_participant(conn, &project_id, participant_id, participant_kind)?;
            conn.query_row(
                "SELECT id, artifact_id, version_number, requester_id, requester_kind,
                        requested_at_ms, status, reviewer_id, decision_note, resolved_at_ms
                 FROM artifact_approvals WHERE id = ?1",
                params![approval_id],
                approval_from_row,
            )
            .optional()
            .map_err(|error| {
                CoreError::runtime(format!("Could not read artifact approval: {error}"), false)
            })
        })
    }

    pub fn list_artifact_approvals(
        &self,
        artifact_id: &str,
        participant_id: &str,
        participant_kind: ParticipantKind,
    ) -> Result<Vec<ArtifactApproval>, CoreError> {
        self.with_conn(|conn| {
            let project_id = project_id_for_artifact(conn, artifact_id)?.ok_or_else(|| {
                CoreError::not_found("artifact", artifact_id, "Artifact does not exist.")
            })?;
            ensure_project_participant(conn, &project_id, participant_id, participant_kind)?;
            let mut statement = conn
                .prepare(
                    "SELECT id, artifact_id, version_number, requester_id, requester_kind,
                            requested_at_ms, status, reviewer_id, decision_note, resolved_at_ms
                     FROM artifact_approvals WHERE artifact_id = ?1
                     ORDER BY version_number, requested_at_ms, id",
                )
                .map_err(|error| {
                    CoreError::runtime(
                        format!("Could not query artifact approvals: {error}"),
                        false,
                    )
                })?;
            let rows = statement
                .query_map(params![artifact_id], approval_from_row)
                .map_err(|error| {
                    CoreError::runtime(format!("Could not read artifact approvals: {error}"), false)
                })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|error| {
                CoreError::runtime(
                    format!("Could not decode artifact approvals: {error}"),
                    false,
                )
            })
        })
    }
}

fn participant_kind_to_str(kind: ParticipantKind) -> &'static str {
    match kind {
        ParticipantKind::OrganizationMember => "organization_member",
        ParticipantKind::Agent => "agent",
    }
}
