use crate::artifacts::authorize_artifact_action;
use crate::database::{db, Storage};
use crate::repo::append_event_to_connection;
use nomibot_core::{
    export_file_name, preview_excerpt, preview_kind, render_export, ArtifactAction, ArtifactExport,
    ArtifactExportFormat, ArtifactPreview, ArtifactPreviewKind, CoreError, DomainEvent,
    DomainEventEnvelope, ParticipantKind,
};
use rusqlite::{params, OptionalExtension, Row, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, SystemTime};

fn format_to_str(format: ArtifactExportFormat) -> &'static str {
    match format {
        ArtifactExportFormat::Original => "original",
        ArtifactExportFormat::Html => "html",
    }
}

fn export_from_row(row: &Row<'_>) -> rusqlite::Result<ArtifactExport> {
    let format: String = row.get(3)?;
    Ok(ArtifactExport {
        id: row.get(0)?,
        artifact_id: row.get(1)?,
        version: row.get::<_, i64>(2)? as u64,
        format: if format == "html" {
            ArtifactExportFormat::Html
        } else {
            ArtifactExportFormat::Original
        },
        file_name: row.get(4)?,
        media_type: row.get(5)?,
        sha256: row.get(6)?,
        size_bytes: row.get::<_, i64>(7)? as u64,
        exported_by: row.get(8)?,
        exported_at_ms: row.get::<_, i64>(9)? as u64,
    })
}

fn missing_artifact(artifact_id: &str) -> CoreError {
    CoreError::not_found("artifact", artifact_id, "Artifact does not exist.")
}

impl Storage {
    pub fn preview_artifact_version(
        &self,
        artifact_id: &str,
        version: u64,
        participant_id: &str,
        participant_kind: ParticipantKind,
    ) -> Result<ArtifactPreview, CoreError> {
        let metadata = self
            .get_artifact_version(artifact_id, version, participant_id, participant_kind)?
            .ok_or_else(|| missing_artifact(artifact_id))?;
        let kind = preview_kind(&metadata.media_type);
        let (excerpt, truncated) = if kind == ArtifactPreviewKind::Text {
            let content = self.read_artifact_version_content(
                artifact_id,
                version,
                participant_id,
                participant_kind,
            )?;
            let (excerpt, truncated) = preview_excerpt(&content);
            (Some(excerpt), truncated)
        } else {
            (None, false)
        };
        Ok(ArtifactPreview {
            artifact_id: metadata.artifact_id,
            version: metadata.version,
            kind,
            media_type: metadata.media_type,
            size_bytes: metadata.size_bytes,
            excerpt,
            truncated,
        })
    }

    /// Records an export and returns its bytes. A version under review, or one a reviewer
    /// rejected, cannot leave the workspace.
    pub fn export_artifact_version(
        &self,
        artifact_id: &str,
        version: u64,
        participant_id: &str,
        participant_kind: ParticipantKind,
        format: ArtifactExportFormat,
        timestamp_ms: u64,
    ) -> Result<(ArtifactExport, Vec<u8>, DomainEventEnvelope), CoreError> {
        let metadata = self
            .get_artifact_version(artifact_id, version, participant_id, participant_kind)?
            .ok_or_else(|| missing_artifact(artifact_id))?;
        let content = self.read_artifact_version_content(
            artifact_id,
            version,
            participant_id,
            participant_kind,
        )?;
        self.with_conn_mut(|conn| {
            let tx = db(
                conn.transaction_with_behavior(TransactionBehavior::Immediate),
                "begin artifact export",
            )?;
            let (project_id, title): (String, String) = db(
                tx.query_row(
                    "SELECT project_id, title FROM artifacts WHERE id = ?1",
                    params![artifact_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional(),
                "read artifact",
            )?
            .ok_or_else(|| missing_artifact(artifact_id))?;
            authorize_artifact_action(
                &tx,
                &project_id,
                participant_id,
                participant_kind,
                ArtifactAction::Export,
            )?;
            let review: Option<String> = db(
                tx.query_row(
                    "SELECT status FROM artifact_approvals
                     WHERE artifact_id = ?1 AND version_number = ?2",
                    params![artifact_id, version as i64],
                    |row| row.get(0),
                )
                .optional(),
                "read artifact review",
            )?;
            match review.as_deref() {
                Some("pending") => {
                    return Err(CoreError::conflict(
                        "This version is waiting for review. Approve it before exporting.",
                        None,
                    ))
                }
                Some("rejected") => {
                    return Err(CoreError::conflict(
                        "A reviewer rejected this version. Export a newer one instead.",
                        None,
                    ))
                }
                _ => {}
            }
            let (media_type, bytes) =
                render_export(&title, &metadata.media_type, content.clone(), format)?;
            let export = ArtifactExport {
                id: uuid::Uuid::new_v4().to_string(),
                artifact_id: artifact_id.to_owned(),
                version,
                format,
                file_name: export_file_name(&title, &media_type),
                media_type,
                sha256: hex::encode(Sha256::digest(&bytes)),
                size_bytes: bytes.len() as u64,
                exported_by: participant_id.to_owned(),
                exported_at_ms: timestamp_ms,
            };
            db(
                tx.execute(
                    "INSERT INTO artifact_exports
                     (id, artifact_id, version_number, format, file_name, media_type, sha256,
                      size_bytes, exported_by, exported_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        export.id,
                        export.artifact_id,
                        export.version as i64,
                        format_to_str(export.format),
                        export.file_name,
                        export.media_type,
                        export.sha256,
                        export.size_bytes as i64,
                        export.exported_by,
                        export.exported_at_ms as i64,
                    ],
                ),
                "record artifact export",
            )?;
            let event = append_event_to_connection(
                &tx,
                DomainEvent::ArtifactExported {
                    export_id: export.id.clone(),
                    artifact_id: export.artifact_id.clone(),
                    version,
                    exported_by: export.exported_by.clone(),
                },
                timestamp_ms,
            )?;
            db(tx.commit(), "commit artifact export")?;
            Ok((export, bytes, event))
        })
    }

    pub fn list_artifact_exports(
        &self,
        artifact_id: &str,
        participant_id: &str,
        participant_kind: ParticipantKind,
    ) -> Result<Vec<ArtifactExport>, CoreError> {
        self.get_artifact(artifact_id, participant_id, participant_kind)?
            .ok_or_else(|| missing_artifact(artifact_id))?;
        self.with_conn(|conn| {
            let mut statement = db(
                conn.prepare(
                    "SELECT id, artifact_id, version_number, format, file_name, media_type,
                            sha256, size_bytes, exported_by, exported_at_ms
                     FROM artifact_exports WHERE artifact_id = ?1
                     ORDER BY exported_at_ms, id",
                ),
                "query artifact exports",
            )?;
            let rows = statement
                .query_map(params![artifact_id], export_from_row)
                .and_then(|rows| rows.collect());
            db(rows, "read artifact exports")
        })
    }

    /// Removes artifact files that a crash or deleted project left behind, once they are older
    /// than `grace`. Only names Nomi generates are touched. Returns how many were removed.
    pub fn collect_orphan_artifact_blobs(&self, grace: Duration) -> Result<usize, CoreError> {
        let root = self.data_dir().join("artifacts").join("sha256");
        self.with_conn_mut(|conn| {
            // Holding the write lock keeps other writers from adopting a blob mid-sweep.
            let tx = db(
                conn.transaction_with_behavior(TransactionBehavior::Immediate),
                "begin artifact cleanup",
            )?;
            let referenced: HashSet<String> = {
                let mut statement = db(
                    tx.prepare("SELECT DISTINCT sha256 FROM artifact_versions"),
                    "query artifact files",
                )?;
                let rows = statement
                    .query_map([], |row| row.get(0))
                    .and_then(|rows| rows.collect());
                db(rows, "read artifact files")?
            };
            let mut removed = 0;
            for folder in read_dir(&root) {
                for path in read_dir(&folder) {
                    let name = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or_default();
                    let staged = name.starts_with(".artifact-") && name.ends_with(".tmp");
                    let blob = name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit());
                    let orphan = staged || (blob && !referenced.contains(name));
                    if orphan && is_older_than(&path, grace) && std::fs::remove_file(&path).is_ok()
                    {
                        removed += 1;
                    }
                }
            }
            db(tx.commit(), "finish artifact cleanup")?;
            Ok(removed)
        })
    }
}

fn read_dir(path: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(path)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default()
}

fn is_older_than(path: &Path, grace: Duration) -> bool {
    std::fs::symlink_metadata(path)
        .ok()
        .filter(|metadata| metadata.is_file())
        .and_then(|metadata| metadata.modified().ok())
        .is_some_and(|modified| {
            SystemTime::now()
                .duration_since(modified)
                .unwrap_or_default()
                >= grace
        })
}
