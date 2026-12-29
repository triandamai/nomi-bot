use crate::database::{db, Storage};
use crate::repo::append_event_to_connection;
use nomibot_core::{
    role_allows, Artifact, ArtifactAction, ArtifactInput, ArtifactKind, ArtifactProvenance, ArtifactVersion, CoreError,
    DomainEvent, DomainEventEnvelope, ParticipantKind,
};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactVersionInput {
    pub media_type: String,
    pub content: Vec<u8>,
    pub provenance: ArtifactProvenance,
    pub input_artifacts: Vec<ArtifactInput>,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewArtifactInput {
    pub project_id: String,
    pub owner_id: String,
    pub owner_kind: ParticipantKind,
    pub title: String,
    pub kind: ArtifactKind,
    pub version: ArtifactVersionInput,
}

fn kind_to_string(kind: ArtifactKind) -> &'static str {
    match kind {
        ArtifactKind::Code => "code",
        ArtifactKind::Document => "document",
        ArtifactKind::Presentation => "presentation",
        ArtifactKind::Image => "image",
        ArtifactKind::Video => "video",
        ArtifactKind::Audio => "audio",
        ArtifactKind::SocialContent => "social_content",
        ArtifactKind::Campaign => "campaign",
        ArtifactKind::Other => "other",
    }
}

fn kind_from_string(kind: &str) -> ArtifactKind {
    match kind {
        "code" => ArtifactKind::Code,
        "document" => ArtifactKind::Document,
        "presentation" => ArtifactKind::Presentation,
        "image" => ArtifactKind::Image,
        "video" => ArtifactKind::Video,
        "audio" => ArtifactKind::Audio,
        "social_content" => ArtifactKind::SocialContent,
        "campaign" => ArtifactKind::Campaign,
        _ => ArtifactKind::Other,
    }
}

fn owner_kind_to_string(kind: ParticipantKind) -> &'static str {
    match kind {
        ParticipantKind::OrganizationMember => "organization_member",
        ParticipantKind::Agent => "agent",
    }
}

/// Checks that a participant belongs to the project and that their role allows the action.
pub(crate) fn authorize_artifact_action(
    conn: &Connection,
    project_id: &str,
    participant_id: &str,
    participant_kind: ParticipantKind,
    action: ArtifactAction,
) -> Result<(), CoreError> {
    let sql = match participant_kind {
        ParticipantKind::OrganizationMember => {
            "SELECT role FROM project_members WHERE project_id = ?1 AND member_id = ?2"
        }
        ParticipantKind::Agent => {
            "SELECT role FROM project_agents WHERE project_id = ?1 AND agent_id = ?2"
        }
    };
    let role: Option<String> = db(
        conn.query_row(sql, params![project_id, participant_id], |row| row.get(0))
            .optional(),
        "verify project participant",
    )?;
    let Some(role) = role else {
        return Err(CoreError::permission_denied(
            "Artifact access requires project participation.",
        ));
    };
    if !role_allows(&role, participant_kind, action) {
        return Err(CoreError::permission_denied(
            "Your role in this project does not allow that.",
        ));
    }
    Ok(())
}

pub(crate) fn ensure_project_participant(
    conn: &Connection,
    project_id: &str,
    participant_id: &str,
    participant_kind: ParticipantKind,
) -> Result<(), CoreError> {
    authorize_artifact_action(
        conn,
        project_id,
        participant_id,
        participant_kind,
        ArtifactAction::Read,
    )
}

fn artifact_from_row(row: &Row<'_>) -> rusqlite::Result<Artifact> {
    let owner_kind: String = row.get(3)?;
    let kind: String = row.get(5)?;
    Ok(Artifact {
        id: row.get(0)?,
        project_id: row.get(1)?,
        owner_id: row.get(2)?,
        owner_kind: if owner_kind == "organization_member" {
            ParticipantKind::OrganizationMember
        } else {
            ParticipantKind::Agent
        },
        title: row.get(4)?,
        kind: kind_from_string(&kind),
        current_version: row.get::<_, i64>(6)? as u64,
        created_at_ms: row.get::<_, i64>(7)? as u64,
        updated_at_ms: row.get::<_, i64>(8)? as u64,
    })
}

fn blob_location(data_dir: &Path, storage_key: &str) -> Result<PathBuf, CoreError> {
    let parts: Vec<&str> = storage_key.split('/').collect();
    if parts.len() != 3
        || parts[0] != "sha256"
        || parts[1].len() != 2
        || parts[2].len() != 64
        || !parts[2]
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        || parts[1] != &parts[2][..2]
    {
        return Err(CoreError::validation(
            Some("storage_key"),
            "Artifact storage reference is invalid.",
        ));
    }
    Ok(data_dir.join("artifacts").join(storage_key))
}

fn persist_blob(data_dir: &Path, content: &[u8]) -> Result<(String, String), CoreError> {
    let sha256 = hex::encode(Sha256::digest(content));
    let storage_key = format!("sha256/{}/{sha256}", &sha256[..2]);
    let path = blob_location(data_dir, &storage_key)?;
    let parent = path
        .parent()
        .ok_or_else(|| CoreError::lifecycle("Artifact storage path has no parent."))?;
    fs::create_dir_all(parent).map_err(|error| {
        CoreError::runtime(format!("Could not create artifact folder: {error}"), false)
    })?;

    if path.exists() {
        let existing = fs::read(&path).map_err(|error| {
            CoreError::runtime(format!("Could not read stored artifact: {error}"), false)
        })?;
        if hex::encode(Sha256::digest(existing)) != sha256 {
            return Err(CoreError::runtime(
                "Stored artifact content does not match its content address.",
                false,
            ));
        }
        return Ok((storage_key, sha256));
    }

    let temporary_path = parent.join(format!(".artifact-{}.tmp", uuid::Uuid::new_v4()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary_path)
        .map_err(|error| CoreError::runtime(format!("Could not stage artifact: {error}"), false))?;
    if let Err(error) = file.write_all(content).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(&temporary_path);
        return Err(CoreError::runtime(
            format!("Could not persist artifact content: {error}"),
            false,
        ));
    }
    drop(file);
    if let Err(error) = fs::rename(&temporary_path, &path) {
        let _ = fs::remove_file(&temporary_path);
        if !path.exists() {
            return Err(CoreError::runtime(
                format!("Could not finalize artifact content: {error}"),
                false,
            ));
        }
    }
    Ok((storage_key, sha256))
}

fn validate_artifact_fields(title: &str, media_type: &str) -> Result<(), CoreError> {
    if title.trim().is_empty() {
        return Err(CoreError::validation(
            Some("title"),
            "Artifact title is required.",
        ));
    }
    validate_version_fields(media_type)
}

fn validate_version_fields(media_type: &str) -> Result<(), CoreError> {
    let Some((kind, subtype)) = media_type.split_once('/') else {
        return Err(CoreError::validation(
            Some("media_type"),
            "Artifact media type must use type/subtype form.",
        ));
    };
    if kind.is_empty()
        || subtype.is_empty()
        || kind.contains(char::is_whitespace)
        || subtype.contains(char::is_whitespace)
    {
        return Err(CoreError::validation(
            Some("media_type"),
            "Artifact media type must use type/subtype form.",
        ));
    }
    Ok(())
}

/// An author may only build on artifacts from projects they belong to.
fn ensure_input_access(
    conn: &Connection,
    inputs: &[ArtifactInput],
    actor_id: &str,
    actor_kind: ParticipantKind,
) -> Result<(), CoreError> {
    for input in inputs {
        let project_id: Option<String> = db(
            conn.query_row(
                "SELECT project_id FROM artifacts WHERE id = ?1",
                params![input.artifact_id],
                |row| row.get(0),
            )
            .optional(),
            "read artifact input",
        )?;
        // A missing input is reported by the lineage check in `insert_version`.
        if let Some(project_id) = project_id {
            ensure_project_participant(conn, &project_id, actor_id, actor_kind)?;
        }
    }
    Ok(())
}

fn insert_version(
    tx: &Transaction<'_>,
    data_dir: &Path,
    artifact_id: &str,
    version: u64,
    input: &ArtifactVersionInput,
) -> Result<ArtifactVersion, CoreError> {
    let ArtifactVersionInput {
        media_type,
        content,
        provenance,
        input_artifacts: inputs,
        timestamp_ms,
    } = input;
    let mut distinct_inputs = std::collections::HashSet::new();
    for input in inputs {
        if input.version == 0 || !distinct_inputs.insert((&input.artifact_id, input.version)) {
            return Err(CoreError::validation(
                Some("input_artifacts"),
                "Artifact inputs must reference distinct, positive versions.",
            ));
        }
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM artifact_versions
                    WHERE artifact_id = ?1 AND version_number = ?2
                )",
                params![input.artifact_id, input.version as i64],
                |row| row.get(0),
            )
            .map_err(|error| {
                CoreError::runtime(
                    format!("Could not validate artifact lineage: {error}"),
                    false,
                )
            })?;
        if !exists {
            return Err(CoreError::validation(
                Some("input_artifacts"),
                "Artifact input version does not exist.",
            ));
        }
    }
    let (storage_key, sha256) = persist_blob(data_dir, content)?;
    let provenance_json = serde_json::to_string(provenance).map_err(|error| {
        CoreError::runtime(format!("Could not encode provenance: {error}"), false)
    })?;
    tx.execute(
        "INSERT INTO artifact_versions
         (artifact_id, version_number, storage_key, media_type, sha256, size_bytes, provenance_json, created_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            artifact_id,
            version as i64,
            storage_key,
            media_type,
            sha256,
            content.len() as i64,
            provenance_json,
            *timestamp_ms as i64,
        ],
    )
    .map_err(|error| CoreError::runtime(format!("Could not save artifact version: {error}"), false))?;

    for input in inputs {
        tx.execute(
            "INSERT INTO artifact_inputs
             (artifact_id, version_number, input_artifact_id, input_version)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                artifact_id,
                version as i64,
                input.artifact_id,
                input.version as i64
            ],
        )
        .map_err(|error| {
            CoreError::validation(
                Some("input_artifacts"),
                format!("Artifact input reference is invalid: {error}"),
            )
        })?;
    }

    Ok(ArtifactVersion {
        artifact_id: artifact_id.to_owned(),
        version,
        storage_key,
        media_type: media_type.to_owned(),
        sha256,
        size_bytes: content.len() as u64,
        provenance: provenance.clone(),
        input_artifacts: inputs.to_vec(),
        created_at_ms: *timestamp_ms,
    })
}

fn artifact_version_from_connection(
    conn: &rusqlite::Connection,
    artifact_id: &str,
    version: u64,
) -> Result<Option<ArtifactVersion>, CoreError> {
    let row = conn
        .query_row(
            "SELECT storage_key, media_type, sha256, size_bytes, provenance_json, created_at_ms
             FROM artifact_versions WHERE artifact_id = ?1 AND version_number = ?2",
            params![artifact_id, version as i64],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            },
        )
        .optional()
        .map_err(|error| {
            CoreError::runtime(format!("Could not read artifact version: {error}"), false)
        })?;
    let Some((storage_key, media_type, sha256, size_bytes, provenance_json, created_at_ms)) = row
    else {
        return Ok(None);
    };
    let provenance: ArtifactProvenance =
        serde_json::from_str(&provenance_json).map_err(|error| {
            CoreError::runtime(
                format!("Stored artifact provenance is invalid: {error}"),
                false,
            )
        })?;
    let mut statement = conn
        .prepare(
            "SELECT input_artifact_id, input_version FROM artifact_inputs
             WHERE artifact_id = ?1 AND version_number = ?2
             ORDER BY input_artifact_id, input_version",
        )
        .map_err(|error| {
            CoreError::runtime(format!("Could not query artifact lineage: {error}"), false)
        })?;
    let input_artifacts = statement
        .query_map(params![artifact_id, version as i64], |row| {
            Ok(ArtifactInput {
                artifact_id: row.get(0)?,
                version: row.get::<_, i64>(1)? as u64,
            })
        })
        .map_err(|error| {
            CoreError::runtime(format!("Could not read artifact lineage: {error}"), false)
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| {
            CoreError::runtime(format!("Could not decode artifact lineage: {error}"), false)
        })?;

    Ok(Some(ArtifactVersion {
        artifact_id: artifact_id.to_owned(),
        version,
        storage_key,
        media_type,
        sha256,
        size_bytes: size_bytes as u64,
        provenance,
        input_artifacts,
        created_at_ms: created_at_ms as u64,
    }))
}

impl Storage {
    pub fn create_artifact(
        &self,
        input: NewArtifactInput,
    ) -> Result<(Artifact, ArtifactVersion), CoreError> {
        let (artifact, version, _) = self.create_artifact_with_events(input)?;
        Ok((artifact, version))
    }

    pub fn create_artifact_with_events(
        &self,
        input: NewArtifactInput,
    ) -> Result<(Artifact, ArtifactVersion, Vec<DomainEventEnvelope>), CoreError> {
        let NewArtifactInput {
            project_id,
            owner_id,
            owner_kind,
            title,
            kind,
            version,
        } = input;
        validate_artifact_fields(&title, &version.media_type)?;
        if project_id.trim().is_empty() || owner_id.trim().is_empty() {
            return Err(CoreError::validation(
                Some("owner"),
                "Artifact project and owner are required.",
            ));
        }
        let artifact_id = uuid::Uuid::new_v4().to_string();
        let data_dir = self.data_dir().to_path_buf();

        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| CoreError::runtime(format!("Could not begin artifact transaction: {error}"), false))?;
            authorize_artifact_action(&tx, &project_id, &owner_id, owner_kind, ArtifactAction::Write)?;
            ensure_input_access(&tx, &version.input_artifacts, &owner_id, owner_kind)?;
            let artifact = Artifact {
                id: artifact_id.clone(),
                project_id: project_id.clone(),
                owner_id: owner_id.clone(),
                owner_kind,
                title: title.trim().to_owned(),
                kind,
                current_version: 1,
                created_at_ms: version.timestamp_ms,
                updated_at_ms: version.timestamp_ms,
            };
            tx.execute(
                "INSERT INTO artifacts
                 (id, project_id, owner_id, owner_kind, title, kind, current_version, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                params![
                    artifact.id,
                    artifact.project_id,
                    artifact.owner_id,
                    owner_kind_to_string(artifact.owner_kind),
                    artifact.title,
                    kind_to_string(artifact.kind),
                    version.timestamp_ms as i64,
                ],
            )
            .map_err(|error| CoreError::runtime(format!("Could not create artifact: {error}"), false))?;
            let initial_version = insert_version(&tx, &data_dir, &artifact.id, 1, &version)?;
            let created_event = append_event_to_connection(
                &tx,
                DomainEvent::ArtifactCreated {
                    artifact_id: artifact.id.clone(),
                    project_id: artifact.project_id.clone(),
                    owner_id: artifact.owner_id.clone(),
                    owner_kind: artifact.owner_kind,
                    title: artifact.title.clone(),
                    kind: artifact.kind,
                },
                version.timestamp_ms,
            )?;
            let version_event = append_event_to_connection(
                &tx,
                artifact_version_event(&initial_version),
                version.timestamp_ms,
            )?;
            tx.commit()
                .map_err(|error| CoreError::runtime(format!("Could not commit artifact: {error}"), false))?;
            Ok((artifact, initial_version, vec![created_event, version_event]))
        })
    }

    pub fn create_artifact_version(
        &self,
        artifact_id: &str,
        actor_id: &str,
        actor_kind: ParticipantKind,
        input: ArtifactVersionInput,
    ) -> Result<(Artifact, ArtifactVersion), CoreError> {
        let (artifact, version, _) =
            self.create_artifact_version_with_event(artifact_id, actor_id, actor_kind, input)?;
        Ok((artifact, version))
    }

    pub fn create_artifact_version_with_event(
        &self,
        artifact_id: &str,
        actor_id: &str,
        actor_kind: ParticipantKind,
        input: ArtifactVersionInput,
    ) -> Result<(Artifact, ArtifactVersion, DomainEventEnvelope), CoreError> {
        validate_version_fields(&input.media_type)?;
        let data_dir = self.data_dir().to_path_buf();
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| CoreError::runtime(format!("Could not begin artifact transaction: {error}"), false))?;
            let existing = tx
                .query_row(
                    "SELECT id, project_id, owner_id, owner_kind, title, kind, current_version, created_at_ms, updated_at_ms
                     FROM artifacts WHERE id = ?1",
                    params![artifact_id],
                    artifact_from_row,
                )
                .optional()
                .map_err(|error| CoreError::runtime(format!("Could not read artifact: {error}"), false))?
                .ok_or_else(|| CoreError::not_found("artifact", artifact_id, "Artifact does not exist."))?;
            authorize_artifact_action(
                &tx,
                &existing.project_id,
                actor_id,
                actor_kind,
                ArtifactAction::Write,
            )?;
            ensure_input_access(&tx, &input.input_artifacts, actor_id, actor_kind)?;
            let next_version = existing.current_version + 1;
            let version = insert_version(&tx, &data_dir, artifact_id, next_version, &input)?;
            tx.execute(
                "UPDATE artifacts SET current_version = ?2, updated_at_ms = ?3 WHERE id = ?1",
                params![artifact_id, next_version as i64, input.timestamp_ms as i64],
            )
            .map_err(|error| CoreError::runtime(format!("Could not update artifact version: {error}"), false))?;
            let event = append_event_to_connection(
                &tx,
                artifact_version_event(&version),
                input.timestamp_ms,
            )?;
            tx.commit()
                .map_err(|error| CoreError::runtime(format!("Could not commit artifact version: {error}"), false))?;
            Ok((
                Artifact {
                    current_version: next_version,
                    updated_at_ms: input.timestamp_ms,
                    ..existing
                },
                version,
                event,
            ))
        })
    }

    pub fn get_artifact(
        &self,
        artifact_id: &str,
        participant_id: &str,
        participant_kind: ParticipantKind,
    ) -> Result<Option<Artifact>, CoreError> {
        self.with_conn(|conn| {
            let artifact = conn
                .query_row(
                "SELECT id, project_id, owner_id, owner_kind, title, kind, current_version, created_at_ms, updated_at_ms
                 FROM artifacts WHERE id = ?1",
                params![artifact_id],
                artifact_from_row,
            )
            .optional()
            .map_err(|error| CoreError::runtime(format!("Could not read artifact: {error}"), false))?;
            if let Some(artifact) = &artifact {
                ensure_project_participant(
                    conn,
                    &artifact.project_id,
                    participant_id,
                    participant_kind,
                )?;
            }
            Ok(artifact)
        })
    }

    pub fn list_project_artifacts(
        &self,
        project_id: &str,
        participant_id: &str,
        participant_kind: ParticipantKind,
    ) -> Result<Vec<Artifact>, CoreError> {
        self.with_conn(|conn| {
            ensure_project_participant(conn, project_id, participant_id, participant_kind)?;
            let mut statement = conn
                .prepare(
                    "SELECT id, project_id, owner_id, owner_kind, title, kind, current_version, created_at_ms, updated_at_ms
                     FROM artifacts WHERE project_id = ?1
                     ORDER BY updated_at_ms DESC, id",
                )
                .map_err(|error| CoreError::runtime(format!("Could not query project artifacts: {error}"), false))?;
            let rows = statement
                .query_map(params![project_id], artifact_from_row)
                .map_err(|error| CoreError::runtime(format!("Could not read project artifacts: {error}"), false))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|error| CoreError::runtime(format!("Could not decode project artifacts: {error}"), false))
        })
    }

    pub fn get_artifact_version(
        &self,
        artifact_id: &str,
        version: u64,
        participant_id: &str,
        participant_kind: ParticipantKind,
    ) -> Result<Option<ArtifactVersion>, CoreError> {
        self.with_conn(|conn| {
            let project_id: Option<String> = conn
                .query_row(
                    "SELECT project_id FROM artifacts WHERE id = ?1",
                    params![artifact_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| {
                    CoreError::runtime(format!("Could not read artifact project: {error}"), false)
                })?;
            let Some(project_id) = project_id else {
                return Ok(None);
            };
            ensure_project_participant(conn, &project_id, participant_id, participant_kind)?;
            artifact_version_from_connection(conn, artifact_id, version)
        })
    }

    pub fn read_artifact_version_content(
        &self,
        artifact_id: &str,
        version: u64,
        participant_id: &str,
        participant_kind: ParticipantKind,
    ) -> Result<Vec<u8>, CoreError> {
        let version = self
            .get_artifact_version(artifact_id, version, participant_id, participant_kind)?
            .ok_or_else(|| {
                CoreError::not_found(
                    "artifact version",
                    format!("{artifact_id}@{version}"),
                    "Artifact version does not exist.",
                )
            })?;
        let path = blob_location(self.data_dir(), &version.storage_key)?;
        let content = fs::read(path).map_err(|error| {
            CoreError::runtime(format!("Could not read artifact content: {error}"), false)
        })?;
        if hex::encode(Sha256::digest(&content)) != version.sha256 {
            return Err(CoreError::runtime(
                "Artifact content failed its integrity check.",
                false,
            ));
        }
        Ok(content)
    }
}

fn artifact_version_event(version: &ArtifactVersion) -> DomainEvent {
    DomainEvent::ArtifactVersionCreated {
        artifact_id: version.artifact_id.clone(),
        version: version.version,
        media_type: version.media_type.clone(),
        sha256: version.sha256.clone(),
        size_bytes: version.size_bytes,
        provenance: version.provenance.clone(),
        input_artifacts: version.input_artifacts.clone(),
    }
}
