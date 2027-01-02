use nomibot_core::*;
use nomibot_storage::*;

#[test]
fn artifact_versions_persist_metadata_lineage_and_binary_outside_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open_at(dir.path()).unwrap();
    let (organization, owner, _) = storage.create_organization("Nomi", 10).unwrap();
    let (project, _) = storage
        .create_project(&organization.id, None, "Build", "", 20)
        .unwrap();
    let provenance = ArtifactProvenance {
        execution_id: Some("execution-1".into()),
        agent_id: Some("writer".into()),
        capability: CapabilityId::DocumentCreate,
    };

    let (artifact, first_version) = storage
        .create_artifact(NewArtifactInput {
            project_id: project.id.clone(),
            owner_id: owner.member_id.clone(),
            owner_kind: ParticipantKind::OrganizationMember,
            title: "Launch brief".into(),
            kind: ArtifactKind::Document,
            version: ArtifactVersionInput {
                media_type: "text/markdown".into(),
                content: b"# Draft\n".to_vec(),
                provenance: provenance.clone(),
                input_artifacts: vec![],
                timestamp_ms: 30,
            },
        })
        .unwrap();
    assert_eq!(first_version.version, 1);
    assert_eq!(first_version.size_bytes, 8);
    assert!(first_version.storage_key.starts_with("sha256/"));
    assert!(dir
        .path()
        .join("artifacts")
        .join(&first_version.storage_key)
        .is_file());
    let created_events = storage.events_after(0, 100).unwrap();
    assert!(created_events.iter().any(|envelope| matches!(
        &envelope.event,
        DomainEvent::ArtifactCreated { artifact_id, project_id, .. }
            if artifact_id == &artifact.id && project_id == &project.id
    )));
    assert!(created_events.iter().any(|envelope| matches!(
        &envelope.event,
        DomainEvent::ArtifactVersionCreated { artifact_id, version, .. }
            if artifact_id == &artifact.id && *version == 1
    )));

    let (updated_artifact, second_version) = storage
        .create_artifact_version(
            &artifact.id,
            &owner.member_id,
            ParticipantKind::OrganizationMember,
            ArtifactVersionInput {
                media_type: "text/markdown".into(),
                content: b"# Reviewed\n".to_vec(),
                provenance,
                input_artifacts: vec![ArtifactInput {
                    artifact_id: artifact.id.clone(),
                    version: 1,
                }],
                timestamp_ms: 40,
            },
        )
        .unwrap();
    assert_eq!(second_version.version, 2);
    assert_eq!(second_version.input_artifacts.len(), 1);
    assert_eq!(updated_artifact.current_version, 2);
    let events = storage.events_after(0, 100).unwrap();
    assert!(events.iter().any(|envelope| matches!(
        &envelope.event,
        DomainEvent::ArtifactVersionCreated { artifact_id, version, input_artifacts, .. }
            if artifact_id == &artifact.id && *version == 2 && input_artifacts.len() == 1
    )));
    let serialized_events = serde_json::to_string(&events).unwrap();
    assert!(!serialized_events.contains("# Draft"));
    assert!(!serialized_events.contains("# Reviewed"));

    let reopened = Storage::open_at(dir.path()).unwrap();
    assert_eq!(
        reopened
            .get_artifact(
                &artifact.id,
                &owner.member_id,
                ParticipantKind::OrganizationMember
            )
            .unwrap(),
        Some(updated_artifact)
    );
    assert_eq!(
        reopened
            .read_artifact_version_content(
                &artifact.id,
                1,
                &owner.member_id,
                ParticipantKind::OrganizationMember
            )
            .unwrap(),
        b"# Draft\n"
    );
    assert_eq!(
        reopened
            .read_artifact_version_content(
                &artifact.id,
                2,
                &owner.member_id,
                ParticipantKind::OrganizationMember
            )
            .unwrap(),
        b"# Reviewed\n"
    );
    assert_eq!(
        reopened
            .get_artifact_version(
                &artifact.id,
                2,
                &owner.member_id,
                ParticipantKind::OrganizationMember
            )
            .unwrap(),
        Some(second_version)
    );
    assert_eq!(
        reopened
            .list_project_artifacts(
                &project.id,
                &owner.member_id,
                ParticipantKind::OrganizationMember
            )
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn artifact_lineage_failure_does_not_advance_version_and_blob_tampering_is_detected() {
    let dir = tempfile::tempdir().unwrap();
    let storage = Storage::open_at(dir.path()).unwrap();
    let (organization, owner, _) = storage.create_organization("Nomi", 10).unwrap();
    let (project, _) = storage
        .create_project(&organization.id, None, "Build", "", 20)
        .unwrap();
    let provenance = ArtifactProvenance {
        execution_id: None,
        agent_id: Some("writer".into()),
        capability: CapabilityId::DocumentCreate,
    };
    let (artifact, version) = storage
        .create_artifact(NewArtifactInput {
            project_id: project.id.clone(),
            owner_id: owner.member_id.clone(),
            owner_kind: ParticipantKind::OrganizationMember,
            title: "Brief".into(),
            kind: ArtifactKind::Document,
            version: ArtifactVersionInput {
                media_type: "text/markdown".into(),
                content: b"draft".to_vec(),
                provenance: provenance.clone(),
                input_artifacts: vec![],
                timestamp_ms: 30,
            },
        })
        .unwrap();

    assert!(storage
        .create_artifact_version(
            &artifact.id,
            &owner.member_id,
            ParticipantKind::OrganizationMember,
            ArtifactVersionInput {
                media_type: "text/markdown".into(),
                content: b"bad lineage".to_vec(),
                provenance,
                input_artifacts: vec![ArtifactInput {
                    artifact_id: "missing-artifact".into(),
                    version: 1,
                }],
                timestamp_ms: 40,
            },
        )
        .is_err());
    assert_eq!(
        storage
            .get_artifact(
                &artifact.id,
                &owner.member_id,
                ParticipantKind::OrganizationMember
            )
            .unwrap()
            .unwrap()
            .current_version,
        1
    );
    assert!(storage
        .get_artifact_version(
            &artifact.id,
            2,
            &owner.member_id,
            ParticipantKind::OrganizationMember
        )
        .unwrap()
        .is_none());

    let blob_path = dir.path().join("artifacts").join(version.storage_key);
    std::fs::write(blob_path, b"modified").unwrap();
    assert!(storage
        .read_artifact_version_content(
            &artifact.id,
            1,
            &owner.member_id,
            ParticipantKind::OrganizationMember
        )
        .is_err());
    storage
        .with_conn_mut(|conn| {
            conn.execute(
                "UPDATE artifact_versions SET storage_key = '../outside' WHERE artifact_id = ?1 AND version_number = 1",
                [&artifact.id],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    assert!(matches!(
        storage.read_artifact_version_content(
            &artifact.id,
            1,
            &owner.member_id,
            ParticipantKind::OrganizationMember
        ),
        Err(CoreError::Validation { .. })
    ));
}

#[test]
fn schema_v5_migrates_to_v7_artifact_and_approval_tables() {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .with_conn_mut(|conn| {
            conn.execute_batch(
                "DROP TABLE artifact_inputs;
                 DROP TABLE artifact_versions;
                 DROP TABLE artifacts;",
            )
            .unwrap();
            drop_task_hierarchy_columns(conn);
            conn.pragma_update(None, "user_version", 5).unwrap();
            migrate(conn)?;
            let version: i32 = conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .unwrap();
            assert_eq!(version, CURRENT_SCHEMA_VERSION);
            let has_artifact_table: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'artifacts')",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(has_artifact_table);
            let has_approval_table: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'artifact_approvals')",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(has_approval_table);
            Ok(())
        })
        .unwrap();
}

#[test]
fn schema_v6_migrates_to_v7_artifact_approval_table() {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .with_conn_mut(|conn| {
            drop_task_hierarchy_columns(conn);
            conn.pragma_update(None, "user_version", 6).unwrap();
            migrate(conn)?;
            let version: i32 = conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .unwrap();
            let has_approval_table: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'artifact_approvals')",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(version, CURRENT_SCHEMA_VERSION);
            assert!(has_approval_table);
            Ok(())
        })
        .unwrap();
}

#[test]
fn artifact_creation_and_revision_require_project_participants() {
    let storage = Storage::open_in_memory().unwrap();
    let (organization, owner, _) = storage.create_organization("Nomi", 10).unwrap();
    let (project, _) = storage
        .create_project(&organization.id, None, "Build", "", 20)
        .unwrap();

    let result = storage.create_artifact(NewArtifactInput {
        project_id: project.id.clone(),
        owner_id: "not-a-project-member".into(),
        owner_kind: ParticipantKind::OrganizationMember,
        title: "Unauthorized".into(),
        kind: ArtifactKind::Document,
        version: ArtifactVersionInput {
            media_type: "text/plain".into(),
            content: b"private".to_vec(),
            provenance: ArtifactProvenance {
                execution_id: None,
                agent_id: None,
                capability: CapabilityId::DocumentCreate,
            },
            input_artifacts: vec![],
            timestamp_ms: 30,
        },
    });
    assert!(result.is_err());

    let (artifact, _) = storage
        .create_artifact(NewArtifactInput {
            project_id: project.id.clone(),
            owner_id: owner.member_id.clone(),
            owner_kind: ParticipantKind::OrganizationMember,
            title: "Brief".into(),
            kind: ArtifactKind::Document,
            version: ArtifactVersionInput {
                media_type: "text/plain".into(),
                content: b"draft".to_vec(),
                provenance: ArtifactProvenance {
                    execution_id: None,
                    agent_id: None,
                    capability: CapabilityId::DocumentCreate,
                },
                input_artifacts: vec![],
                timestamp_ms: 41,
            },
        })
        .unwrap();
    assert!(storage
        .create_artifact_version(
            &artifact.id,
            "not-a-project-member",
            ParticipantKind::OrganizationMember,
            ArtifactVersionInput {
                media_type: "text/plain".into(),
                content: b"unauthorized edit".to_vec(),
                provenance: ArtifactProvenance {
                    execution_id: None,
                    agent_id: None,
                    capability: CapabilityId::DocumentCreate,
                },
                input_artifacts: vec![],
                timestamp_ms: 42,
            },
        )
        .is_err());
}

#[test]
fn artifact_reads_require_project_participation() {
    let storage = Storage::open_in_memory().unwrap();
    let (organization, owner, _) = storage.create_organization("Nomi", 10).unwrap();
    let (project, _) = storage
        .create_project(&organization.id, None, "Build", "", 20)
        .unwrap();
    let (artifact, _) = storage
        .create_artifact(NewArtifactInput {
            project_id: project.id.clone(),
            owner_id: owner.member_id,
            owner_kind: ParticipantKind::OrganizationMember,
            title: "Brief".into(),
            kind: ArtifactKind::Document,
            version: ArtifactVersionInput {
                media_type: "text/plain".into(),
                content: b"private".to_vec(),
                provenance: ArtifactProvenance {
                    execution_id: None,
                    agent_id: None,
                    capability: CapabilityId::DocumentCreate,
                },
                input_artifacts: vec![],
                timestamp_ms: 30,
            },
        })
        .unwrap();
    let outsider_id = uuid::Uuid::new_v4().to_string();

    let unauthorized_artifact = storage.get_artifact(
        &artifact.id,
        &outsider_id,
        ParticipantKind::OrganizationMember,
    );
    assert!(
        matches!(
            &unauthorized_artifact,
            Err(CoreError::PermissionDenied { .. })
        ),
        "expected permission denied, got {unauthorized_artifact:?}"
    );
    assert!(matches!(
        storage.get_artifact_version(
            &artifact.id,
            1,
            &outsider_id,
            ParticipantKind::OrganizationMember
        ),
        Err(CoreError::PermissionDenied { .. })
    ));
    assert!(matches!(
        storage.read_artifact_version_content(
            &artifact.id,
            1,
            &outsider_id,
            ParticipantKind::OrganizationMember
        ),
        Err(CoreError::PermissionDenied { .. })
    ));
    assert!(matches!(
        storage.list_project_artifacts(
            &project.id,
            &outsider_id,
            ParticipantKind::OrganizationMember
        ),
        Err(CoreError::PermissionDenied { .. })
    ));
}

#[test]
fn artifact_approval_is_version_scoped_human_reviewed_and_audited() {
    let storage = Storage::open_in_memory().unwrap();
    let (organization, owner, _) = storage.create_organization("Nomi", 10).unwrap();
    let (project, _) = storage
        .create_project(&organization.id, None, "Build", "", 20)
        .unwrap();
    let reviewer_id = uuid::Uuid::new_v4().to_string();
    storage
        .with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO organization_members (organization_id, member_id, role, joined_at_ms)
                 VALUES (?1, ?2, 'member', 25)",
                rusqlite::params![organization.id, reviewer_id],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    storage
        .add_project_member(&project.id, &reviewer_id, "reviewer", 26)
        .unwrap();
    let (artifact, _) = storage
        .create_artifact(NewArtifactInput {
            project_id: project.id.clone(),
            owner_id: owner.member_id.clone(),
            owner_kind: ParticipantKind::OrganizationMember,
            title: "Review me".into(),
            kind: ArtifactKind::Document,
            version: ArtifactVersionInput {
                media_type: "text/plain".into(),
                content: b"reviewable content".to_vec(),
                provenance: ArtifactProvenance {
                    execution_id: None,
                    agent_id: None,
                    capability: CapabilityId::DocumentCreate,
                },
                input_artifacts: vec![],
                timestamp_ms: 30,
            },
        })
        .unwrap();

    let pending = storage
        .request_artifact_approval(
            &artifact.id,
            1,
            &owner.member_id,
            ParticipantKind::OrganizationMember,
            40,
        )
        .unwrap();
    assert_eq!(pending.status, ArtifactApprovalStatus::Pending);
    assert!(matches!(
        storage.request_artifact_approval(
            &artifact.id,
            1,
            &owner.member_id,
            ParticipantKind::OrganizationMember,
            41
        ),
        Err(CoreError::Conflict { .. })
    ));
    assert!(matches!(
        storage.resolve_artifact_approval(
            &pending.id,
            "agent-approver",
            ParticipantKind::Agent,
            ArtifactApprovalDecision::Approve,
            None,
            45
        ),
        Err(CoreError::PermissionDenied { .. })
    ));
    assert!(matches!(
        storage.resolve_artifact_approval(
            &pending.id,
            &owner.member_id,
            ParticipantKind::OrganizationMember,
            ArtifactApprovalDecision::Approve,
            None,
            46
        ),
        Err(CoreError::PermissionDenied { .. })
    ));
    assert!(matches!(
        storage.list_artifact_approvals(
            &artifact.id,
            "not-a-project-member",
            ParticipantKind::OrganizationMember
        ),
        Err(CoreError::PermissionDenied { .. })
    ));

    let approved = storage
        .resolve_artifact_approval(
            &pending.id,
            &reviewer_id,
            ParticipantKind::OrganizationMember,
            ArtifactApprovalDecision::Approve,
            Some("Reviewed and approved.".into()),
            50,
        )
        .unwrap();
    assert_eq!(approved.status, ArtifactApprovalStatus::Approved);
    assert_eq!(approved.reviewer_id.as_deref(), Some(reviewer_id.as_str()));
    assert_eq!(approved.resolved_at_ms, Some(50));
    assert!(matches!(
        storage.request_artifact_approval(
            &artifact.id,
            1,
            &owner.member_id,
            ParticipantKind::OrganizationMember,
            51
        ),
        Err(CoreError::Conflict { .. })
    ));
    let (_, revision) = storage
        .create_artifact_version(
            &artifact.id,
            &owner.member_id,
            ParticipantKind::OrganizationMember,
            ArtifactVersionInput {
                media_type: "text/plain".into(),
                content: b"revised content".to_vec(),
                provenance: ArtifactProvenance {
                    execution_id: None,
                    agent_id: None,
                    capability: CapabilityId::DocumentCreate,
                },
                input_artifacts: vec![],
                timestamp_ms: 55,
            },
        )
        .unwrap();
    let next_version_request = storage
        .request_artifact_approval(
            &artifact.id,
            revision.version,
            &owner.member_id,
            ParticipantKind::OrganizationMember,
            60,
        )
        .unwrap();
    assert_eq!(next_version_request.version, 2);
    assert_eq!(next_version_request.status, ArtifactApprovalStatus::Pending);
    let approvals = storage
        .list_artifact_approvals(
            &artifact.id,
            &owner.member_id,
            ParticipantKind::OrganizationMember,
        )
        .unwrap();
    assert_eq!(approvals, vec![approved, next_version_request]);
    let events = storage.events_after(0, 100).unwrap();
    assert!(events.iter().any(|envelope| matches!(
        &envelope.event,
        DomainEvent::ArtifactApprovalRequested { approval_id, version, .. }
            if approval_id == &pending.id && *version == 1
    )));
    assert!(events.iter().any(|envelope| matches!(
        &envelope.event,
        DomainEvent::ArtifactApprovalResolved { approval_id, decision, .. }
            if approval_id == &pending.id && *decision == ArtifactApprovalDecision::Approve
    )));
    let serialized_events = serde_json::to_string(&events).unwrap();
    assert!(!serialized_events.contains("Reviewed and approved."));
}

#[test]
fn provider_credentials_are_not_retained_or_returned_inline() {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .upsert_provider(&ProviderConfig {
            id: "custom".into(),
            label: "Custom".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://example.test/v1".into(),
            default_model: "model-a".into(),
            api_key_secret: Some("provider:custom".into()),
            api_key_inline: Some("sensitive-provider-key".into()),
            enabled: true,
        })
        .unwrap();

    let provider = storage.list_providers().unwrap().remove(0);
    assert_eq!(provider.api_key_secret.as_deref(), Some("provider:custom"));
    assert_eq!(provider.api_key_inline, None);
    let persisted_inline: Option<String> = storage
        .with_conn(|conn| {
            Ok(conn
                .query_row(
                    "SELECT legacy_inline_credential FROM provider_accounts WHERE id = 'custom'",
                    [],
                    |row| row.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(persisted_inline, None);
}

#[test]
fn provider_accounts_keep_provider_identity_and_legacy_provider_dto_compatible() {
    let storage = Storage::open_in_memory().unwrap();
    let account = ProviderAccount {
        id: "openai-work".into(),
        provider_id: ProviderKind::OpenAiCompatible,
        label: "Work OpenAI".into(),
        base_url: "https://api.example.test/v1".into(),
        default_model_id: "model-a".into(),
        auth_method: ProviderAuthMethod::CredentialReference,
        credential_ref: Some("provider:openai-work".into()),
        enabled: true,
    };
    let second_account = ProviderAccount {
        id: "openai-personal".into(),
        provider_id: ProviderKind::OpenAiCompatible,
        label: "Personal OpenAI".into(),
        base_url: "https://api.example.test/v1".into(),
        default_model_id: "model-b".into(),
        auth_method: ProviderAuthMethod::None,
        credential_ref: None,
        enabled: true,
    };

    storage.upsert_provider_account(&account).unwrap();
    storage.upsert_provider_account(&second_account).unwrap();

    assert_eq!(
        storage.get_provider_account("openai-work").unwrap(),
        Some(account.clone())
    );
    assert_eq!(
        storage.list_provider_accounts().unwrap(),
        vec![second_account, account]
    );
    let legacy = storage
        .list_providers()
        .unwrap()
        .into_iter()
        .find(|provider| provider.id == "openai-work")
        .unwrap();
    assert_eq!(legacy.id, "openai-work");
    assert_eq!(legacy.kind, ProviderKind::OpenAiCompatible);
    assert_eq!(legacy.default_model, "model-a");
    assert_eq!(
        legacy.api_key_secret.as_deref(),
        Some("provider:openai-work")
    );
    assert_eq!(legacy.api_key_inline, None);

    let invalid_account = ProviderAccount {
        id: "missing-credential".into(),
        provider_id: ProviderKind::Anthropic,
        label: "Missing credential".into(),
        base_url: String::new(),
        default_model_id: "model-a".into(),
        auth_method: ProviderAuthMethod::CredentialReference,
        credential_ref: None,
        enabled: true,
    };
    assert!(storage.upsert_provider_account(&invalid_account).is_err());
}

#[test]
fn provider_account_schema_migrates_legacy_rows_and_keeps_secrets_migration_only() {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .with_conn_mut(|conn| {
            conn.execute_batch(
                "DROP TABLE provider_accounts;
                 CREATE TABLE providers (
                     id TEXT PRIMARY KEY,
                     label TEXT NOT NULL,
                     kind TEXT NOT NULL,
                     base_url TEXT NOT NULL,
                     default_model TEXT NOT NULL,
                     api_key_secret TEXT,
                     api_key_inline TEXT,
                     enabled INTEGER NOT NULL DEFAULT 1
                 );",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO providers
                 (id, label, kind, base_url, default_model, api_key_secret, api_key_inline, enabled)
                 VALUES ('legacy', 'Legacy', 'open_ai_compatible', 'https://legacy.test/v1',
                         'model-old', NULL, 'old-key', 0)",
                [],
            )
            .unwrap();
            drop_task_hierarchy_columns(conn);
            conn.pragma_update(None, "user_version", 4).unwrap();
            migrate(conn)?;
            Ok(())
        })
        .unwrap();

    let account = storage.get_provider_account("legacy").unwrap().unwrap();
    assert_eq!(account.provider_id, ProviderKind::OpenAiCompatible);
    assert_eq!(account.label, "Legacy");
    assert_eq!(account.base_url, "https://legacy.test/v1");
    assert_eq!(account.default_model_id, "model-old");
    assert_eq!(account.auth_method, ProviderAuthMethod::CredentialReference);
    assert_eq!(account.credential_ref.as_deref(), Some("provider:legacy"));
    assert!(!account.enabled);
    assert_eq!(
        storage.legacy_provider_credentials_for_migration().unwrap(),
        vec![("provider:legacy".into(), "old-key".into())]
    );
    let serialized = serde_json::to_string(&account).unwrap();
    assert!(!serialized.contains("old-key"));
    assert!(!serialized.contains("provider:legacy"));
}

#[test]
fn legacy_provider_credential_migration_assigns_reference_and_clears_database_value() {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO provider_accounts
                 (id, provider_id, label, base_url, default_model_id, auth_method,
                  credential_ref, legacy_inline_credential, enabled)
                 VALUES ('legacy', 'open_ai_compatible', 'Legacy', '', 'model-a',
                         'credential_reference', 'provider:legacy', 'old-key', 1)",
                [],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();

    let credentials = storage.legacy_provider_credentials_for_migration().unwrap();
    assert_eq!(
        credentials,
        vec![("provider:legacy".into(), "old-key".into())]
    );
    storage.clear_legacy_provider_credentials().unwrap();
    let provider = storage.list_providers().unwrap().remove(0);
    assert_eq!(provider.api_key_secret.as_deref(), Some("provider:legacy"));
    assert_eq!(provider.api_key_inline, None);
}

#[test]
fn migrations_are_idempotent_and_refuse_newer_schema() {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .with_conn_mut(|conn| {
            migrate(conn)?;
            let v: i32 = conn
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap();
            assert_eq!(v, CURRENT_SCHEMA_VERSION);
            conn.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION + 5)
                .unwrap();
            assert!(matches!(migrate(conn), Err(CoreError::Lifecycle { .. })));
            Ok(())
        })
        .unwrap();
}

#[test]
fn fifo_queue_and_crash_recovery() {
    let s = Storage::open_in_memory().unwrap();
    let q1 = s
        .enqueue_item("a1", "a1", "t1", "user", "first", "{}")
        .unwrap();
    let q2 = s
        .enqueue_item("a1", "a1", "t1", "user", "second", "{}")
        .unwrap();

    let (claimed, _, _, _) = s.claim_next_queued("a1").unwrap().unwrap();
    assert_eq!(claimed, q1.id);

    // Simulate crash while running -> recovery puts q1 back in queued order
    assert_eq!(s.recover_stale_queue().unwrap(), 1);
    let list = s.list_queue("a1").unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, q1.id);
    assert_eq!(list[1].id, q2.id);

    s.pause_or_resume_queue("a1", true).unwrap();
    assert!(s.claim_next_queued("a1").unwrap().is_none());
    s.pause_or_resume_queue("a1", false).unwrap();
    assert_eq!(s.claim_next_queued("a1").unwrap().unwrap().0, q1.id);
}

#[test]
fn hybrid_memory_search_combines_vector_and_fts5() {
    let s = Storage::open_in_memory().unwrap();
    let m1 = MemoryItem {
        id: "m1".into(),
        content: "Prefers Rust and GPUI for desktop apps".into(),
        kind: MemoryKind::Preference,
        scope: MemoryScopeKind::GlobalUser,
        scope_id: None,
        weight: 2.0,
        pinned: true,
        archived: false,
        created_at_ms: 1,
        last_used_at_ms: None,
    };
    let m2 = MemoryItem {
        id: "m2".into(),
        content: "Uses PostgreSQL for production billing".into(),
        kind: MemoryKind::Fact,
        scope: MemoryScopeKind::GlobalUser,
        scope_id: None,
        weight: 1.0,
        pinned: false,
        archived: false,
        created_at_ms: 2,
        last_used_at_ms: None,
    };
    s.upsert_memory(&m1, Some(&[0.9, 0.1, 0.0])).unwrap();
    s.upsert_memory(&m2, Some(&[0.0, 0.1, 0.9])).unwrap();

    let hits = s
        .search_memories_hybrid("Rust GPUI", Some(&[1.0, 0.0, 0.0]), None, 0.2, 5)
        .unwrap();
    assert!(!hits.is_empty());
    assert_eq!(hits[0].id, "m1");
}

#[test]
fn workflow_revision_conflict_detection_works() {
    let s = Storage::open_in_memory().unwrap();
    let wf = WorkflowGraph {
        id: "wf1".into(),
        name: "Release".into(),
        description: "".into(),
        revision: 0,
        nodes: vec![WorkflowNode {
            id: "n1".into(),
            label: "Trigger".into(),
            kind: WorkflowNodeKind::Trigger,
            agent_id: None,
            prompt: None,
            condition_expr: None,
            config: serde_json::json!({}),
            x: 0.0,
            y: 0.0,
        }],
        edges: vec![],
        max_loop_iterations: 2,
        schedule: None,
    };
    let v1 = s.save_workflow(&wf, None).unwrap();
    assert_eq!(v1.revision, 1);
    assert!(matches!(
        s.save_workflow(&wf, Some(99)),
        Err(CoreError::Conflict {
            current_revision: Some(1),
            ..
        })
    ));
    let v2 = s.save_workflow(&wf, Some(1)).unwrap();
    assert_eq!(v2.revision, 2);
}

#[test]
fn agent_table_sandbox_enforces_read_only_and_masks_secrets() {
    let tmp = tempfile::tempdir().unwrap();
    AgentTableSandbox::execute_write(
        tmp.path(),
        "agent-1",
        "CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT)",
    )
    .unwrap();
    AgentTableSandbox::execute_write(
        tmp.path(),
        "agent-1",
        "INSERT INTO notes (body) VALUES ('leak sk-ant-api03-1234567890abcdefghij')",
    )
    .unwrap();

    let tables = AgentTableSandbox::list_tables(tmp.path(), "agent-1").unwrap();
    assert_eq!(tables, vec![("notes".into(), 1)]);

    assert!(AgentTableSandbox::query_read_only(tmp.path(), "agent-1", "DROP TABLE notes").is_err());
    let (cols, rows, truncated) =
        AgentTableSandbox::query_read_only(tmp.path(), "agent-1", "SELECT id, body FROM notes")
            .unwrap();
    assert_eq!(cols, vec!["id", "body"]);
    assert!(!truncated);
    assert!(rows[0]["body"].as_str().unwrap().contains("[REDACTED]"));
}

#[test]
fn pairing_codes_and_device_tokens_work_once_and_revoke() {
    let s = Storage::open_in_memory().unwrap();
    s.create_pairing_code("PAIR-1234", Some("Phone"), 5000)
        .unwrap();
    assert!(s.consume_pairing_code("PAIR-1234", 1000).unwrap());
    assert!(!s.consume_pairing_code("PAIR-1234", 1000).unwrap());

    let dev = s
        .insert_paired_device("d1", "iPhone", "ios", "secret-tok")
        .unwrap();
    assert_eq!(
        s.verify_device_token("secret-tok").unwrap(),
        Some(dev.id.clone())
    );
    s.revoke_paired_device(&dev.id).unwrap();
    assert_eq!(s.verify_device_token("secret-tok").unwrap(), None);
}

#[test]
fn meta_key_value_round_trip_and_delete() {
    let s = Storage::open_in_memory().unwrap();
    assert_eq!(s.get_meta("auth.locale").unwrap(), None);

    s.set_meta("auth.locale", "en").unwrap();
    assert_eq!(s.get_meta("auth.locale").unwrap(), Some("en".into()));

    s.set_meta("auth.locale", "id").unwrap();
    assert_eq!(s.get_meta("auth.locale").unwrap(), Some("id".into()));

    s.delete_meta("auth.locale").unwrap();
    assert_eq!(s.get_meta("auth.locale").unwrap(), None);
}

#[test]
fn organization_projects_context_and_agent_memberships_are_isolated() {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO agents (id, name, title, avatar_seed, accent_color, system_soul, workspace_dir, runtime_kind, provider_id, model_id, permission_level, created_at_ms, updated_at_ms)
                 VALUES ('atlas', 'Atlas', '', 'atlas', '#000000', '', '/tmp/atlas', 'native', 'ollama', 'model', 'confined', 1, 1)",
                [],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    let (org, owner, org_event) = storage.create_organization("Nomi", 10).unwrap();
    assert_eq!(owner.role, OrganizationRole::Owner);
    assert_eq!(owner.organization_id, org.id);
    assert_eq!(org_event.schema_version, CURRENT_EVENT_SCHEMA_VERSION);

    let (department, department_event) = storage
        .create_department(&org.id, "Engineering", "Build the platform", 20)
        .unwrap();
    assert_eq!(department.organization_id, org.id);
    assert_eq!(
        department_event.event,
        DomainEvent::DepartmentCreated {
            department_id: department.id.clone(),
            organization_id: org.id.clone(),
            name: "Engineering".into(),
        }
    );

    let (first, _) = storage
        .create_project(
            &org.id,
            Some(&department.id),
            "Build Nomi",
            "Core platform",
            30,
        )
        .unwrap();
    let (second, _) = storage
        .create_project(&org.id, None, "Market Nomi", "Launch campaign", 31)
        .unwrap();
    let (first_context, _) = storage
        .update_project_context(&first.id, 0, "Engineering context", 40)
        .unwrap();
    let (second_context, _) = storage
        .update_project_context(&second.id, 0, "Marketing context", 41)
        .unwrap();

    assert_eq!(first_context.revision, 1);
    assert_eq!(second_context.revision, 1);
    assert_eq!(
        storage.get_project_context(&first.id).unwrap().content,
        "Engineering context"
    );
    assert_eq!(
        storage.get_project_context(&second.id).unwrap().content,
        "Marketing context"
    );
    assert!(matches!(
        storage.update_project_context(&first.id, 0, "stale", 42),
        Err(CoreError::Conflict { .. })
    ));

    let (project_agent, _) = storage
        .add_project_agent(&first.id, "atlas", "architect", 50)
        .unwrap();
    let (department_agent, _) = storage
        .add_department_agent(&department.id, "atlas", 51)
        .unwrap();
    assert_eq!(project_agent.participant_id, "atlas");
    assert_eq!(project_agent.participant_kind, ParticipantKind::Agent);
    assert_eq!(department_agent.participant_id, "atlas");
    assert_eq!(department_agent.participant_kind, ParticipantKind::Agent);

    let projects = storage.list_projects(&org.id).unwrap();
    assert_eq!(projects.len(), 2);
    assert_eq!(
        projects
            .iter()
            .find(|p| p.id == first.id)
            .unwrap()
            .department_id
            .as_deref(),
        Some(department.id.as_str())
    );
    let project_participants = storage.list_project_participants(&first.id).unwrap();
    assert_eq!(project_participants.len(), 2);
    assert!(project_participants
        .iter()
        .any(|p| p.participant_id == owner.member_id
            && p.participant_kind == ParticipantKind::OrganizationMember
            && p.role == "owner"));
    assert!(project_participants
        .iter()
        .any(|p| p.participant_id == "atlas" && p.participant_kind == ParticipantKind::Agent));
    let second_participants = storage.list_project_participants(&second.id).unwrap();
    assert_eq!(second_participants.len(), 1);
    assert_eq!(second_participants[0].participant_id, owner.member_id);
    assert_eq!(
        storage
            .list_department_participants(&department.id)
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        storage.list_departments(&org.id).unwrap(),
        vec![department.clone()]
    );
    let events = storage.events_after(0, 50).unwrap();
    assert_eq!(events.len(), 8);
    assert!(events
        .iter()
        .all(|event| event.schema_version == CURRENT_EVENT_SCHEMA_VERSION));

    storage
        .with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO organization_members (organization_id, member_id, role, joined_at_ms)
                 VALUES (?1, 'member-2', 'member', 55)",
                [&org.id],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    let (project_member, _) = storage
        .add_project_member(&first.id, "member-2", "reviewer", 56)
        .unwrap();
    let (department_member, _) = storage
        .add_department_member(&department.id, "member-2", "member", 57)
        .unwrap();
    assert_eq!(
        project_member.participant_kind,
        ParticipantKind::OrganizationMember
    );
    assert_eq!(
        department_member.participant_kind,
        ParticipantKind::OrganizationMember
    );

    let (other_org, other_owner, _) = storage.create_organization("Other org", 60).unwrap();
    assert_eq!(owner.member_id, other_owner.member_id);
    let (other_department, _) = storage
        .create_department(&other_org.id, "Other team", "", 61)
        .unwrap();
    assert!(matches!(
        storage.add_project_member(&first.id, "not-a-member", "reviewer", 62),
        Err(CoreError::NotFound { .. })
    ));
    let sequence_before_failed_write = storage.latest_seq().unwrap();
    assert!(storage
        .create_project(
            &org.id,
            Some(&other_department.id),
            "Invalid project",
            "",
            63
        )
        .is_err());
    assert_eq!(storage.latest_seq().unwrap(), sequence_before_failed_write);
    assert!(storage.list_projects(&other_org.id).unwrap().is_empty());
}

#[test]
fn schema_v1_database_migrates_forward_without_losing_existing_rows() {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .with_conn_mut(|conn| {
            conn.execute("INSERT INTO agents (id, name, title, avatar_seed, accent_color, system_soul, workspace_dir, runtime_kind, provider_id, model_id, permission_level, created_at_ms, updated_at_ms) VALUES ('legacy', 'Legacy', '', 'legacy', '#000000', '', '/tmp/legacy', 'native', 'ollama', 'model', 'confined', 1, 1)", [])
                .unwrap();
            conn.execute_batch(
                "DROP TABLE crew_installs;
                 DROP TABLE crew_packages;
                 DROP TABLE automation_runs;
                 DROP TABLE automations;
                 DROP TABLE task_deliverables;
                 DROP TABLE task_plans;
                 ALTER TABLE approvals DROP COLUMN consumed_at_ms;
                 ALTER TABLE approvals DROP COLUMN arguments_hash;
                 ALTER TABLE approvals DROP COLUMN execution_attempt_id;
                 ALTER TABLE approvals DROP COLUMN execution_task_id;
                 DROP TABLE execution_operation_receipts;
                 DROP TABLE task_execution_attempts;
                 DROP TABLE task_dependencies;
                 DROP TABLE task_command_receipts;
                 DROP TABLE tasks;
                 DROP INDEX idx_domain_events_event_id;
                 DROP INDEX idx_domain_events_correlation;
                 ALTER TABLE domain_events DROP COLUMN causation_id;
                 ALTER TABLE domain_events DROP COLUMN correlation_id;
                 ALTER TABLE domain_events DROP COLUMN event_id;
                 ALTER TABLE domain_events DROP COLUMN schema_version;
                 DROP TABLE project_members;
                 DROP TABLE project_agents;
                 DROP TABLE project_contexts;
                 DROP TABLE projects;
                 DROP TABLE department_members;
                 DROP TABLE department_agents;
                 DROP TABLE departments;
                 DROP TABLE organization_members;
                 DROP TABLE organizations;",
            )
            .unwrap();
            conn.execute_batch(
                "DROP TABLE provider_accounts;
                 CREATE TABLE providers (
                     id TEXT PRIMARY KEY,
                     label TEXT NOT NULL,
                     kind TEXT NOT NULL,
                     base_url TEXT NOT NULL,
                     default_model TEXT NOT NULL,
                     api_key_secret TEXT,
                     api_key_inline TEXT,
                     enabled INTEGER NOT NULL DEFAULT 1
                 );",
            )
            .unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            migrate(conn)
        })
        .unwrap();

    assert_eq!(storage.get_agent("legacy").unwrap().unwrap().name, "Legacy");
    assert_eq!(
        storage.create_organization("Migrated", 2).unwrap().0.name,
        "Migrated"
    );
    storage
        .with_conn(|conn| {
            for table in [
                "task_plans",
                "task_deliverables",
                "automations",
                "automation_runs",
                "crew_packages",
                "crew_installs",
            ] {
                conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
            }
            Ok(())
        })
        .unwrap();
}

#[test]
fn v1_event_rows_gain_schema_version_one_during_migration() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE agents (id TEXT PRIMARY KEY);
         CREATE TABLE domain_events (
             seq INTEGER PRIMARY KEY AUTOINCREMENT,
             timestamp_ms INTEGER NOT NULL,
             payload_json TEXT NOT NULL
         );
         INSERT INTO domain_events (timestamp_ms, payload_json)
         VALUES (123, '{\"type\":\"agent_created\",\"agent_id\":\"legacy\",\"name\":\"Legacy\"}');
         PRAGMA user_version = 1;",
    )
    .unwrap();

    migrate(&mut conn).unwrap();
    let (schema_version, timestamp_ms, event_id): (i64, i64, String) = conn
        .query_row(
            "SELECT schema_version, timestamp_ms, event_id FROM domain_events WHERE seq = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(schema_version, 1);
    assert_eq!(timestamp_ms, 123);
    assert_eq!(event_id, "legacy-1");
    assert_eq!(
        conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i32>(0))
            .unwrap(),
        CURRENT_SCHEMA_VERSION
    );
}

#[test]
fn v2_event_rows_keep_their_schema_and_gain_stable_event_ids_in_v3() {
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE agents (id TEXT PRIMARY KEY);
         CREATE TABLE projects (id TEXT PRIMARY KEY);
         CREATE TABLE domain_events (
             seq INTEGER PRIMARY KEY AUTOINCREMENT,
             schema_version INTEGER NOT NULL DEFAULT 1,
             timestamp_ms INTEGER NOT NULL,
             payload_json TEXT NOT NULL
         );
         INSERT INTO domain_events (schema_version, timestamp_ms, payload_json)
         VALUES (2, 456, '{\"type\":\"project_created\",\"project_id\":\"p1\",\"organization_id\":\"o1\",\"name\":\"Nomi\"}');
         PRAGMA user_version = 2;",
    )
    .unwrap();

    migrate(&mut conn).unwrap();
    let (schema_version, event_id, correlation_id, causation_id): (
        i64,
        String,
        Option<String>,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT schema_version, event_id, correlation_id, causation_id
             FROM domain_events WHERE seq = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(schema_version, 2);
    assert_eq!(event_id, "legacy-1");
    assert_eq!(correlation_id, None);
    assert_eq!(causation_id, None);
    assert_eq!(
        conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i32>(0))
            .unwrap(),
        CURRENT_SCHEMA_VERSION
    );
}

#[test]
fn schema_v3_migrates_to_current_attempts_accounts_artifacts_and_hierarchy() {
    let storage = Storage::open_in_memory().unwrap();
    let (organization, _, _) = storage.create_organization("Migration", 1).unwrap();
    let (project, _) = storage
        .create_project(&organization.id, None, "Migration project", "", 2)
        .unwrap();
    let task = storage
        .apply_task_command(
            "migration-task",
            &Command::CreateTask {
                project_id: project.id,
                title: "Preserve task".into(),
                description: String::new(),
                priority: TaskPriority::Normal,
                assignee: None,
            },
            3,
        )
        .unwrap();
    let CommandResult::Created { id: task_id } = task.result else {
        panic!("expected task id");
    };
    storage
        .with_conn_mut(|conn| {
            conn.execute_batch(
                "DROP TABLE execution_operation_receipts;
                 DROP TABLE task_execution_attempts;
                 DROP TABLE provider_accounts;
                 CREATE TABLE providers (
                     id TEXT PRIMARY KEY,
                     label TEXT NOT NULL,
                     kind TEXT NOT NULL,
                     base_url TEXT NOT NULL,
                     default_model TEXT NOT NULL,
                     api_key_secret TEXT,
                     api_key_inline TEXT,
                     enabled INTEGER NOT NULL DEFAULT 1
                 );
                 DROP INDEX idx_tasks_parent;
                 ALTER TABLE approvals DROP COLUMN consumed_at_ms;
                 ALTER TABLE approvals DROP COLUMN arguments_hash;
                 ALTER TABLE approvals DROP COLUMN execution_attempt_id;
                 ALTER TABLE approvals DROP COLUMN execution_task_id;
                 ALTER TABLE tasks DROP COLUMN parent_task_id;
                 PRAGMA user_version = 3;",
            )
            .unwrap();
            migrate(conn)?;
            let version: i32 = conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .unwrap();
            let has_attempts: bool = conn
                .query_row(
                    "SELECT EXISTS(
                    SELECT 1 FROM sqlite_master
                    WHERE type = 'table' AND name = 'task_execution_attempts'
                )",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(version, CURRENT_SCHEMA_VERSION);
            assert!(has_attempts);
            let has_parent_column: bool = conn
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM pragma_table_info('tasks')
                        WHERE name = 'parent_task_id'
                    )",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(has_parent_column);
            let has_retry_due_time: bool = conn
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM pragma_table_info('task_execution_attempts')
                        WHERE name = 'available_at_ms'
                    )",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(has_retry_due_time);
            Ok(())
        })
        .unwrap();
    let migrated_task = storage.get_task(&task_id).unwrap().unwrap();
    assert_eq!(migrated_task.title, "Preserve task");
    assert_eq!(migrated_task.parent_task_id, None);
}

#[test]
fn schema_v8_migration_preserves_running_attempt_checkpoint_and_fencing() {
    let storage = Storage::open_in_memory().unwrap();
    let (organization, _, _) = storage.create_organization("Migration", 1).unwrap();
    let (project, _) = storage
        .create_project(&organization.id, None, "Migration project", "", 2)
        .unwrap();
    let created = storage
        .apply_task_command(
            "v5-task-create",
            &Command::CreateTask {
                project_id: project.id,
                title: "Preserve running work".into(),
                description: String::new(),
                priority: TaskPriority::Normal,
                assignee: None,
            },
            3,
        )
        .unwrap();
    let CommandResult::Created { id: task_id } = created.result else {
        panic!("expected task id");
    };
    storage
        .apply_task_command(
            "v5-task-start",
            &Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::InProgress,
            },
            4,
        )
        .unwrap();
    let attempt = storage
        .enqueue_execution_attempt("v5-attempt-create", &task_id, 1_000)
        .unwrap()
        .value;
    let claimed = storage
        .claim_next_execution("v5-attempt-claim", "worker-old", 1_001, 50)
        .unwrap()
        .value
        .unwrap();
    let checkpoint = serde_json::json!({"stage": "compile", "cursor": 17});
    storage
        .save_execution_checkpoint(
            "v5-checkpoint",
            &attempt.id,
            "worker-old",
            claimed.lease_generation,
            0,
            &checkpoint,
            1_002,
        )
        .unwrap();

    storage
        .with_conn_mut(|conn| {
            conn.execute_batch(
                "ALTER TABLE approvals DROP COLUMN consumed_at_ms;
                 ALTER TABLE approvals DROP COLUMN arguments_hash;
                 ALTER TABLE approvals DROP COLUMN execution_attempt_id;
                 ALTER TABLE approvals DROP COLUMN execution_task_id;
                 DROP INDEX idx_execution_active_task;
                 DROP INDEX idx_execution_claim;
                 DROP INDEX idx_execution_task_history;
                 CREATE TABLE task_execution_attempts_v5 (
                     id TEXT PRIMARY KEY,
                     task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                     attempt_number INTEGER NOT NULL CHECK (attempt_number > 0),
                     status TEXT NOT NULL CHECK (status IN ('queued', 'running', 'succeeded', 'failed')),
                     lease_owner TEXT,
                     lease_generation INTEGER NOT NULL DEFAULT 0 CHECK (lease_generation >= 0),
                     lease_expires_at_ms INTEGER,
                     checkpoint_json TEXT,
                     checkpoint_revision INTEGER NOT NULL DEFAULT 0 CHECK (checkpoint_revision >= 0),
                     created_at_ms INTEGER NOT NULL,
                     updated_at_ms INTEGER NOT NULL,
                     finished_at_ms INTEGER,
                     UNIQUE (task_id, attempt_number),
                     CHECK (
                         (status = 'running' AND lease_owner IS NOT NULL
                             AND lease_expires_at_ms IS NOT NULL AND lease_generation > 0)
                         OR
                         (status <> 'running' AND lease_owner IS NULL
                             AND lease_expires_at_ms IS NULL)
                     ),
                     CHECK (
                         (status IN ('succeeded', 'failed') AND finished_at_ms IS NOT NULL)
                         OR
                         (status IN ('queued', 'running') AND finished_at_ms IS NULL)
                     )
                 );
                 INSERT INTO task_execution_attempts_v5
                 SELECT id, task_id, attempt_number, status, lease_owner,
                        lease_generation, lease_expires_at_ms, checkpoint_json,
                        checkpoint_revision, created_at_ms, updated_at_ms, finished_at_ms
                 FROM task_execution_attempts;
                 DROP TABLE task_execution_attempts;
                 ALTER TABLE task_execution_attempts_v5 RENAME TO task_execution_attempts;
                 CREATE UNIQUE INDEX idx_execution_active_task
                     ON task_execution_attempts(task_id) WHERE status IN ('queued', 'running');
                 CREATE INDEX idx_execution_claim
                     ON task_execution_attempts(status, lease_expires_at_ms, created_at_ms, id);
                 CREATE INDEX idx_execution_task_history
                     ON task_execution_attempts(task_id, attempt_number);
                 PRAGMA user_version = 8;",
            )
            .unwrap();
            migrate(conn)
        })
        .unwrap();

    let migrated = storage.get_execution_attempt(&attempt.id).unwrap().unwrap();
    assert_eq!(migrated.status, ExecutionAttemptStatus::Running);
    assert_eq!(migrated.lease_owner.as_deref(), Some("worker-old"));
    assert_eq!(migrated.lease_generation, claimed.lease_generation);
    assert_eq!(migrated.lease_expires_at_ms, Some(1_051));
    assert_eq!(migrated.checkpoint_revision, 1);
    assert_eq!(migrated.checkpoint.as_ref().unwrap(), &checkpoint);
    let reclaimed = storage
        .claim_next_execution("v5-attempt-reclaim", "worker-new", 1_052, 50)
        .unwrap()
        .value
        .unwrap();
    assert_eq!(reclaimed.id, attempt.id);
    assert_eq!(reclaimed.lease_generation, claimed.lease_generation + 1);
}

#[test]
fn organization_and_project_context_survive_storage_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let organization_id;
    let project_id;
    let owner_id;
    {
        let storage = Storage::open_at(dir.path()).unwrap();
        let (organization, owner, _) = storage.create_organization("Nomi", 10).unwrap();
        let (project, _) = storage
            .create_project(&organization.id, None, "Build Nomi", "", 20)
            .unwrap();
        storage
            .update_project_context(&project.id, 0, "Persisted project context", 30)
            .unwrap();
        organization_id = organization.id;
        project_id = project.id;
        owner_id = owner.member_id;
    }

    let reopened = Storage::open_at(dir.path()).unwrap();
    assert_eq!(
        reopened.list_organizations().unwrap()[0].id,
        organization_id
    );
    assert_eq!(
        reopened.list_projects(&organization_id).unwrap()[0].id,
        project_id
    );
    assert_eq!(
        reopened.get_project_context(&project_id).unwrap().content,
        "Persisted project context"
    );
    let (_, next_owner, _) = reopened.create_organization("Second org", 40).unwrap();
    assert_eq!(next_owner.member_id, owner_id);
}

#[test]
fn task_and_idempotency_receipt_survive_storage_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let project_id;
    let title = "Persist the task";
    let description = "Task state must survive a restart.";
    let created_id;
    let created_seq;
    {
        let storage = Storage::open_at(dir.path()).unwrap();
        let (organization, _, _) = storage.create_organization("Nomi", 10).unwrap();
        let (project, _) = storage
            .create_project(&organization.id, None, "Build Nomi", "", 20)
            .unwrap();
        project_id = project.id;
        let task_command = Command::CreateTask {
            project_id: project_id.clone(),
            title: title.into(),
            description: description.into(),
            priority: TaskPriority::High,
            assignee: None,
        };
        let created = storage
            .apply_task_command("durable-create", &task_command, 30)
            .unwrap();
        let CommandResult::Created { id } = created.result else {
            panic!("expected task ID");
        };
        created_id = id;
        created_seq = created.committed_seq;
        let event = created.events.into_iter().next().unwrap();
        assert!(event.event_id.is_some());
        assert_eq!(event.causation_id.as_deref(), Some("durable-create"));
        assert_eq!(storage.latest_seq().unwrap(), created_seq);
    }

    let reopened = Storage::open_at(dir.path()).unwrap();
    let task = reopened.get_task(&created_id).unwrap().unwrap();
    assert_eq!(task.project_id, project_id);
    assert_eq!(task.status, TaskStatus::Pending);
    assert_eq!(task.priority, TaskPriority::High);
    let replayed = reopened
        .apply_task_command(
            "durable-create",
            &Command::CreateTask {
                project_id,
                title: title.into(),
                description: description.into(),
                priority: TaskPriority::High,
                assignee: None,
            },
            40,
        )
        .unwrap();
    assert_eq!(replayed.result, CommandResult::Created { id: created_id });
    assert_eq!(replayed.committed_seq, created_seq);
    assert!(replayed.events.is_empty());
    assert_eq!(reopened.latest_seq().unwrap(), created_seq);
}

#[test]
fn execution_attempts_checkpoint_and_fenced_leases_recover_after_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let task_id;
    let attempt_id;
    let first_claim_generation;
    let checkpoint = serde_json::json!({
        "stage": "compile",
        "completed_units": ["core", "storage"],
    });
    let seq_after_checkpoint;

    {
        let storage = Storage::open_at(dir.path()).unwrap();
        let (organization, _, _) = storage.create_organization("Nomi", 10).unwrap();
        let (project, _) = storage
            .create_project(&organization.id, None, "Build Nomi", "", 20)
            .unwrap();
        let created = storage
            .apply_task_command(
                "execution-task-create",
                &Command::CreateTask {
                    project_id: project.id,
                    title: "Build the engine".into(),
                    description: String::new(),
                    priority: TaskPriority::High,
                    assignee: None,
                },
                30,
            )
            .unwrap();
        let CommandResult::Created { id } = created.result else {
            panic!("expected task ID");
        };
        task_id = id;
        storage
            .apply_task_command(
                "execution-task-start",
                &Command::SetTaskStatus {
                    task_id: task_id.clone(),
                    status: TaskStatus::InProgress,
                },
                40,
            )
            .unwrap();

        let queued = storage
            .enqueue_execution_attempt("attempt-create-1", &task_id, 50)
            .unwrap();
        assert_eq!(queued.value.attempt_number, 1);
        assert_eq!(queued.value.status, ExecutionAttemptStatus::Queued);
        attempt_id = queued.value.id.clone();
        let sequence_after_queue = storage.latest_seq().unwrap();
        let repeated_queue = storage
            .enqueue_execution_attempt("attempt-create-1", &task_id, 51)
            .unwrap();
        assert_eq!(repeated_queue.value.id, attempt_id);
        assert!(repeated_queue.event.is_none());
        assert_eq!(storage.latest_seq().unwrap(), sequence_after_queue);
        let reused_operation_id =
            storage.enqueue_execution_attempt("attempt-create-1", "different-task", 52);
        assert!(matches!(
            reused_operation_id,
            Err(CoreError::Conflict { .. })
        ));

        let claimed = storage
            .claim_next_execution("worker-a-claim-1", "worker-a", 1_000, 1_000)
            .unwrap();
        let claimed = claimed.value.unwrap();
        assert_eq!(claimed.id, attempt_id);
        assert_eq!(claimed.lease_generation, 1);
        assert_eq!(claimed.lease_expires_at_ms, Some(2_000));
        first_claim_generation = claimed.lease_generation;
        let early_claim = storage
            .claim_next_execution("worker-b-early-claim", "worker-b", 1_500, 1_000)
            .unwrap();
        assert!(early_claim.value.is_none());
        assert!(early_claim.event.is_none());

        let sequence_before_secret_checkpoint = storage.latest_seq().unwrap();
        let secret_checkpoint = storage.save_execution_checkpoint(
            "checkpoint-with-secret",
            &attempt_id,
            "worker-a",
            first_claim_generation,
            0,
            &serde_json::json!({"provider_key": "sk-ant-12345678901234567890"}),
            1_050,
        );
        assert!(matches!(
            secret_checkpoint,
            Err(CoreError::Validation { .. })
        ));
        assert_eq!(
            storage.latest_seq().unwrap(),
            sequence_before_secret_checkpoint
        );

        let saved = storage
            .save_execution_checkpoint(
                "checkpoint-1",
                &attempt_id,
                "worker-a",
                first_claim_generation,
                0,
                &checkpoint,
                1_100,
            )
            .unwrap();
        assert_eq!(saved.value.checkpoint_revision, 1);
        seq_after_checkpoint = storage.latest_seq().unwrap();
        let replayed_checkpoint = storage
            .save_execution_checkpoint(
                "checkpoint-1",
                &attempt_id,
                "worker-a",
                first_claim_generation,
                0,
                &checkpoint,
                1_200,
            )
            .unwrap();
        assert_eq!(replayed_checkpoint.value.checkpoint_revision, 1);
        assert!(replayed_checkpoint.event.is_none());
        assert_eq!(storage.latest_seq().unwrap(), seq_after_checkpoint);
    }

    let reopened = Storage::open_at(dir.path()).unwrap();
    let reclaimed = reopened
        .claim_next_execution("worker-b-claim-1", "worker-b", 2_001, 1_000)
        .unwrap();
    let reclaimed = reclaimed.value.unwrap();
    assert_eq!(reclaimed.id, attempt_id);
    assert_eq!(reclaimed.lease_generation, first_claim_generation + 1);
    assert_eq!(reclaimed.lease_owner.as_deref(), Some("worker-b"));
    assert_eq!(reclaimed.checkpoint_revision, 1);
    assert_eq!(reclaimed.checkpoint, Some(checkpoint.clone()));

    let sequence_after_reclaim = reopened.latest_seq().unwrap();
    let stale_checkpoint = reopened.save_execution_checkpoint(
        "stale-worker-checkpoint",
        &attempt_id,
        "worker-a",
        first_claim_generation,
        1,
        &serde_json::json!({"stage": "stale"}),
        2_100,
    );
    assert!(matches!(stale_checkpoint, Err(CoreError::Conflict { .. })));
    assert_eq!(reopened.latest_seq().unwrap(), sequence_after_reclaim);

    let superseded_claim_replay =
        reopened.claim_next_execution("worker-a-claim-1", "worker-a", 2_100, 1_000);
    assert!(matches!(
        superseded_claim_replay,
        Err(CoreError::Conflict { .. })
    ));
    assert_eq!(reopened.latest_seq().unwrap(), sequence_after_reclaim);

    let stale_revision = reopened.save_execution_checkpoint(
        "stale-revision-checkpoint",
        &attempt_id,
        "worker-b",
        first_claim_generation + 1,
        0,
        &serde_json::json!({"stage": "stale-revision"}),
        2_100,
    );
    assert!(matches!(stale_revision, Err(CoreError::Conflict { .. })));
    assert_eq!(reopened.latest_seq().unwrap(), sequence_after_reclaim);

    let reclaimed_again = reopened
        .claim_next_execution("worker-b-claim-1", "worker-b", 2_101, 1_000)
        .unwrap();
    assert_eq!(reclaimed_again.value.unwrap().lease_generation, 2);
    assert!(reclaimed_again.event.is_none());
    assert_eq!(reopened.latest_seq().unwrap(), sequence_after_reclaim);

    let renewed = reopened
        .renew_execution_lease(
            "renew-lease-1",
            &attempt_id,
            "worker-b",
            first_claim_generation + 1,
            2_150,
            1_000,
        )
        .unwrap();
    assert_eq!(renewed.value.lease_expires_at_ms, Some(3_150));
    let renewed_replay = reopened
        .renew_execution_lease(
            "renew-lease-1",
            &attempt_id,
            "worker-b",
            first_claim_generation + 1,
            2_160,
            1_000,
        )
        .unwrap();
    assert_eq!(renewed_replay.value.lease_expires_at_ms, Some(3_150));
    assert!(renewed_replay.event.is_none());

    let finished = reopened
        .finish_execution_attempt(
            "finish-attempt-1",
            &attempt_id,
            "worker-b",
            first_claim_generation + 1,
            ExecutionAttemptStatus::Succeeded,
            2_200,
        )
        .unwrap();
    assert_eq!(finished.value.status, ExecutionAttemptStatus::Succeeded);
    assert!(finished.value.lease_owner.is_none());
    let final_seq = reopened.latest_seq().unwrap();
    let repeated_finish = reopened
        .finish_execution_attempt(
            "finish-attempt-1",
            &attempt_id,
            "worker-b",
            first_claim_generation + 1,
            ExecutionAttemptStatus::Succeeded,
            2_300,
        )
        .unwrap();
    assert_eq!(
        repeated_finish.value.status,
        ExecutionAttemptStatus::Succeeded
    );
    assert!(repeated_finish.event.is_none());
    assert_eq!(reopened.latest_seq().unwrap(), final_seq);

    let execution_events = reopened
        .events_after(0, 100)
        .unwrap()
        .into_iter()
        .filter(|event| {
            matches!(
                &event.event,
                DomainEvent::ExecutionClaimed { .. }
                    | DomainEvent::ExecutionLeaseRenewed { .. }
                    | DomainEvent::ExecutionCheckpointSaved { .. }
                    | DomainEvent::ExecutionAttemptFinished { .. }
            )
        })
        .collect::<Vec<_>>();
    assert!(execution_events.iter().all(|event| {
        event.event_id.is_some()
            && event.correlation_id.as_deref() == Some(task_id.as_str())
            && event.causation_id.is_some()
    }));
    assert!(execution_events.iter().any(|event| matches!(
        &event.event,
        DomainEvent::ExecutionClaimed {
            lease_generation: 2,
            reclaimed: true,
            ..
        }
    )));
    assert!(execution_events.iter().any(|event| matches!(
        &event.event,
        DomainEvent::ExecutionCheckpointSaved {
            checkpoint_revision: 1,
            ..
        }
    )));
    let zero_limit_events = reopened
        .execution_events_for_attempt(&attempt_id, 0)
        .unwrap();
    assert_eq!(zero_limit_events.len(), 1);
    assert!(matches!(
        zero_limit_events[0].event,
        DomainEvent::ExecutionAttemptQueued { .. }
    ));
}

#[test]
fn retryable_execution_failures_use_bounded_exponential_backoff() {
    let storage = Storage::open_in_memory().unwrap();
    let (organization, _, _) = storage.create_organization("Nomi", 10).unwrap();
    let (project, _) = storage
        .create_project(&organization.id, None, "Retry project", "", 20)
        .unwrap();
    let created = storage
        .apply_task_command(
            "retry-task-create",
            &Command::CreateTask {
                project_id: project.id,
                title: "Retry the build".into(),
                description: String::new(),
                priority: TaskPriority::High,
                assignee: None,
            },
            30,
        )
        .unwrap();
    let CommandResult::Created { id: task_id } = created.result else {
        panic!("expected task ID");
    };
    storage
        .apply_task_command(
            "retry-task-start",
            &Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::InProgress,
            },
            40,
        )
        .unwrap();

    let first = storage
        .enqueue_execution_attempt("retry-attempt-1", &task_id, 100)
        .unwrap()
        .value;
    let first_claim = storage
        .claim_next_execution("retry-claim-1", "worker-a", 101, 10_000)
        .unwrap()
        .value
        .unwrap();
    storage
        .retry_execution_attempt(
            "retry-failure-1",
            &first.id,
            "worker-a",
            first_claim.lease_generation,
            200,
        )
        .unwrap();

    let sequence_after_first_retry = storage.latest_seq().unwrap();
    let retry_replay = storage
        .retry_execution_attempt(
            "retry-failure-1",
            &first.id,
            "worker-a",
            first_claim.lease_generation,
            201,
        )
        .unwrap();
    assert_eq!(retry_replay.value.id, first.id);
    assert!(retry_replay.event.is_none());
    assert_eq!(storage.latest_seq().unwrap(), sequence_after_first_retry);

    let attempts = storage.list_execution_attempts(&task_id).unwrap();
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[0].status, ExecutionAttemptStatus::Failed);
    assert_eq!(attempts[1].status, ExecutionAttemptStatus::Queued);
    assert_eq!(attempts[1].available_at_ms, 1_200);
    assert_eq!(
        storage.get_task(&task_id).unwrap().unwrap().status,
        TaskStatus::InProgress
    );
    assert!(storage
        .claim_next_execution("retry-claim-before-due", "worker-b", 1_199, 10_000)
        .unwrap()
        .value
        .is_none());

    let second_claim = storage
        .claim_next_execution("retry-claim-2", "worker-b", 1_200, 10_000)
        .unwrap()
        .value
        .unwrap();
    storage
        .retry_execution_attempt(
            "retry-failure-2",
            &second_claim.id,
            "worker-b",
            second_claim.lease_generation,
            1_300,
        )
        .unwrap();
    let attempts = storage.list_execution_attempts(&task_id).unwrap();
    assert_eq!(attempts.len(), 3);
    assert_eq!(attempts[2].available_at_ms, 3_300);

    let third_claim = storage
        .claim_next_execution("retry-claim-3", "worker-c", 3_300, 10_000)
        .unwrap()
        .value
        .unwrap();
    storage
        .retry_execution_attempt(
            "retry-failure-3",
            &third_claim.id,
            "worker-c",
            third_claim.lease_generation,
            3_400,
        )
        .unwrap();
    assert_eq!(storage.list_execution_attempts(&task_id).unwrap().len(), 3);
    assert_eq!(
        storage.get_task(&task_id).unwrap().unwrap().status,
        TaskStatus::Failed
    );
}

#[test]
fn cancelling_a_task_cancels_and_fences_its_active_execution_attempt() {
    let storage = Storage::open_in_memory().unwrap();
    let (organization, _, _) = storage.create_organization("Nomi", 10).unwrap();
    let (project, _) = storage
        .create_project(&organization.id, None, "Cancel project", "", 20)
        .unwrap();
    let created = storage
        .apply_task_command(
            "cancel-task-create",
            &Command::CreateTask {
                project_id: project.id,
                title: "Cancel the build".into(),
                description: String::new(),
                priority: TaskPriority::Normal,
                assignee: None,
            },
            30,
        )
        .unwrap();
    let CommandResult::Created { id: task_id } = created.result else {
        panic!("expected task ID");
    };
    storage
        .apply_task_command(
            "cancel-task-start",
            &Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::InProgress,
            },
            40,
        )
        .unwrap();
    let attempt = storage
        .enqueue_execution_attempt("cancel-attempt-create", &task_id, 50)
        .unwrap()
        .value;
    let claimed = storage
        .claim_next_execution("cancel-attempt-claim", "worker-a", 51, 10_000)
        .unwrap()
        .value
        .unwrap();

    storage
        .apply_task_command(
            "cancel-task",
            &Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::Cancelled,
            },
            60,
        )
        .unwrap();

    let attempts = storage.list_execution_attempts(&task_id).unwrap();
    assert_eq!(attempts[0].status, ExecutionAttemptStatus::Cancelled);
    assert!(storage
        .finish_execution_attempt(
            "cancel-stale-finish",
            &attempt.id,
            "worker-a",
            claimed.lease_generation,
            ExecutionAttemptStatus::Succeeded,
            61,
        )
        .is_err());
    assert_eq!(
        storage.get_task(&task_id).unwrap().unwrap().status,
        TaskStatus::Cancelled
    );
}

/// Returns a freshly created database to its pre-hierarchy task layout.
fn drop_task_hierarchy_columns(conn: &rusqlite::Connection) {
    conn.execute_batch(
        "DROP INDEX idx_tasks_parent;
         ALTER TABLE tasks DROP COLUMN parent_task_id;",
    )
    .unwrap();
}

#[test]
fn chats_from_the_old_studio_list_are_found_again() {
    let storage = Storage::open_in_memory().unwrap();
    storage.ensure_main_thread("atlas").unwrap();
    let say = |id: &str, thread: &str, role: MessageRole, text: &str, at: u64| {
        storage
            .append_message(&MessageView {
                id: id.into(),
                conversation_id: "atlas".into(),
                thread_id: thread.into(),
                role,
                sender_name: "Someone".into(),
                sender_agent_id: None,
                text: text.into(),
                blocks: vec![],
                created_at_ms: at,
            })
            .unwrap();
    };
    say("m1", "studio-1", MessageRole::User, "Storyboard for\nthe launch film", 10);
    say("m2", "studio-1", MessageRole::Assistant, "Here it is", 20);
    // Work done for a task has its own page and is not a chat.
    say("m3", "task-thread-1", MessageRole::User, "Do the task", 30);

    storage.recover_studio_chats().unwrap();
    storage.recover_studio_chats().unwrap();
    let threads = storage.list_threads("atlas").unwrap();
    let found: Vec<_> = threads.iter().filter(|t| !t.is_main).collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "studio-1");
    assert_eq!(found[0].title, "Storyboard for the launch film");
    assert_eq!((found[0].message_count, found[0].updated_at_ms), (2, 20));
}

#[test]
fn projects_from_schema_v13_keep_working_without_a_type_or_folder() {
    let storage = Storage::open_in_memory().unwrap();
    let organization = storage.create_organization("Acme", 1).unwrap().0;
    let project = storage
        .create_project(&organization.id, None, "Old", "", 2)
        .unwrap()
        .0;
    storage
        .with_conn_mut(|conn| {
            conn.execute_batch("DROP TABLE project_workspaces;")
                .unwrap();
            conn.pragma_update(None, "user_version", 13).unwrap();
            migrate(conn)
        })
        .unwrap();
    assert_eq!((project.kind, &project.folder), (None, &None));
    assert_eq!(storage.get_project(&project.id).unwrap(), Some(project));
}

#[test]
fn threads_from_the_whole_crew_are_listed_with_their_last_message() {
    let s = Storage::open_in_memory().unwrap();
    let say = |conversation: &str, thread: &str, role, text: &str, at: u64| {
        s.append_message(&MessageView {
            id: format!("{thread}-{at}"),
            conversation_id: conversation.into(),
            thread_id: thread.into(),
            role,
            sender_name: "x".into(),
            sender_agent_id: None,
            text: text.into(),
            blocks: vec![],
            created_at_ms: at,
        })
        .unwrap();
    };
    s.with_conn(|conn| {
        conn.execute_batch(
            "INSERT INTO channels (id, name, created_at_ms, updated_at_ms) VALUES ('room', 'Launch room', 1, 1);",
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
    let agent = sample_thread_agent(&s);
    let main = s.ensure_main_thread(&agent).unwrap();
    let fresh = s.create_thread(&agent, NEW_THREAD_TITLE, None, None).unwrap();
    let named = s.create_thread(&agent, "Launch film", None, None).unwrap();
    // Nothing was said yet, so there is nothing to list.
    assert!(s.recent_threads(10).unwrap().is_empty());

    say(&agent, &main, MessageRole::User, "Hello", 1);
    say(&agent, &main, MessageRole::Assistant, "Hi there", 2);
    say(&agent, &fresh, MessageRole::User, "What should I ask an oat milk supplier?\nI need it today", 3);
    say(&agent, &fresh, MessageRole::User, "Any more?", 4);
    say(&agent, &named, MessageRole::User, "Storyboard", 5);
    say("room", "ch-room", MessageRole::Assistant, "Ready", 6);
    say("someone-removed", "old", MessageRole::User, "Lost", 7);
    s.insert_approval(
        "a", &agent, &agent, &named, "write_file", "Save", None, None, None, None,
    )
    .unwrap();

    let found = s.recent_threads(10).unwrap();
    let titles: Vec<_> = found.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Launch room", "Launch film", "What should I ask an oat milk supplier?", "Koda"]
    );
    assert!(found[0].is_room && !found[1].is_room);
    assert!(found[1].waiting && !found[2].waiting);
    assert_eq!((found[2].last.as_str(), found[2].from_person), ("Any more?", true));
    assert_eq!((found[3].last.as_str(), found[3].from_person), ("Hi there", false));
    assert_eq!(s.recent_threads(1).unwrap().len(), 1);
}

fn sample_thread_agent(storage: &Storage) -> String {
    let agent = AgentProfile {
        id: "koda".into(),
        name: "Koda".into(),
        title: "Helper".into(),
        avatar_seed: "koda".into(),
        accent_color: String::new(),
        system_soul: String::new(),
        base_soul_id: None,
        workspace_dir: String::new(),
        runtime_kind: AgentRuntimeKind::Native,
        acp_flavor: None,
        acp_command: None,
        provider_id: "ollama".into(),
        model_id: "m".into(),
        permission_level: PermissionLevel::Confined,
        pinned: false,
        hidden: false,
        uses_memory: false,
        max_tool_turns: 1,
        enabled_tools: vec![],
        enabled_mcp_servers: vec![],
        created_at_ms: 1,
        updated_at_ms: 1,
    };
    storage.upsert_agent(&agent).unwrap();
    agent.id
}

#[test]
fn a_workflow_runs_once_at_a_time_and_its_last_run_is_found() {
    let storage = Storage::open_in_memory().unwrap();
    let run = |id: &str, workflow: &str| WorkflowRunView {
        id: id.into(),
        workflow_id: workflow.into(),
        status: "running".into(),
        current_node: None,
        output: None,
        started_at_ms: 1,
        finished_at_ms: None,
    };
    assert!(storage.start_workflow_run(&run("1", "a")).unwrap());
    assert!(!storage.start_workflow_run(&run("2", "a")).unwrap());
    assert!(storage.start_workflow_run(&run("3", "b")).unwrap());

    assert!(storage.stop_workflow_run("1", 9).unwrap());
    assert!(!storage.stop_workflow_run("1", 10).unwrap());
    let stopped = storage.get_workflow_run("1").unwrap().unwrap();
    assert_eq!((stopped.status.as_str(), stopped.finished_at_ms), ("stopped", Some(9)));

    // One that waits for a person is still going.
    assert!(storage.start_workflow_run(&run("4", "a")).unwrap());
    let waiting = WorkflowRunView { status: "awaiting_approval".into(), ..run("4", "a") };
    storage.record_workflow_run(&waiting).unwrap();
    assert!(!storage.start_workflow_run(&run("5", "a")).unwrap());

    let last = storage.last_workflow_runs().unwrap();
    let ids: Vec<_> = last.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["4", "3"]);
}

fn daily(id: &str, enabled: bool) -> WorkflowGraph {
    WorkflowGraph {
        id: id.into(),
        name: id.into(),
        description: String::new(),
        revision: 1,
        nodes: vec![],
        edges: vec![],
        max_loop_iterations: 1,
        schedule: Some(WorkflowSchedule { every: WorkflowEvery::Day, minute: 480, enabled }),
    }
}

#[test]
fn a_scheduled_workflow_is_due_once_however_long_the_app_was_closed() {
    const DAY: u64 = 86_400_000;
    let storage = Storage::open_in_memory().unwrap();
    let now = nomibot_storage::now_ms();
    storage.save_workflow(&daily("on", true), None).unwrap();
    storage.save_workflow(&daily("off", false), None).unwrap();
    assert!(storage.claim_due_workflows(now).unwrap().is_empty());
    let later = now + 10 * DAY;
    assert_eq!(storage.claim_due_workflows(later).unwrap(), ["on"]);
    assert!(storage.claim_due_workflows(later).unwrap().is_empty());
    assert_eq!(storage.claim_due_workflows(later + 2 * DAY).unwrap(), ["on"]);

    // Turned off or removed, it no longer starts.
    storage.save_workflow(&daily("on", false), None).unwrap();
    assert!(storage.claim_due_workflows(later + 9 * DAY).unwrap().is_empty());
    storage.save_workflow(&daily("on", true), None).unwrap();
    storage.delete_workflow("on").unwrap();
    assert!(storage.claim_due_workflows(later + 9 * DAY).unwrap().is_empty());
}

#[test]
fn schema_v14_gains_workflow_schedules() {
    let storage = Storage::open_in_memory().unwrap();
    storage
        .with_conn_mut(|conn| {
            conn.execute_batch("DROP TABLE IF EXISTS workflow_schedules;").unwrap();
            conn.pragma_update(None, "user_version", 14).unwrap();
            migrate(conn)
        })
        .unwrap();
    storage.save_workflow(&daily("on", true), None).unwrap();
    let later = nomibot_storage::now_ms() + 90_000_000;
    assert_eq!(storage.claim_due_workflows(later).unwrap(), ["on"]);
}

#[test]
fn schema_v15_gains_usage_which_outlives_the_crew_member() {
    use nomibot_core::UsagePeriod::{Month, Week};
    let storage = Storage::open_in_memory().unwrap();
    storage
        .with_conn_mut(|conn| {
            conn.execute_batch("DROP TABLE IF EXISTS usage_requests;").unwrap();
            conn.pragma_update(None, "user_version", 15).unwrap();
            migrate(conn)
        })
        .unwrap();
    let id = sample_thread_agent(&storage);
    let mut agent = storage.get_agent(&id).unwrap().unwrap();
    let now = nomibot_storage::now_ms();
    storage.record_request(&agent, now).unwrap();
    // More than a month ago.
    storage.record_request(&agent, now - 40 * 86_400_000).unwrap();
    assert_eq!(storage.usage(Week, now).unwrap().total, 1);

    // A new name is used for earlier work too.
    agent.name = "Koda Two".into();
    agent.runtime_kind = AgentRuntimeKind::AcpCli;
    agent.acp_flavor = Some(AcpFlavor::Codex);
    storage.upsert_agent(&agent).unwrap();
    storage.record_request(&agent, now).unwrap();
    let report = storage.usage(Month, now).unwrap();
    assert_eq!(report.crew.len(), 1);
    assert_eq!((report.crew[0].name.as_str(), report.crew[0].count), ("Koda Two", 2));
    assert_eq!(report.sources.len(), 2);

    // An app chosen earlier does not count once the member runs on a provider again.
    agent.runtime_kind = AgentRuntimeKind::Native;
    storage.record_request(&agent, now).unwrap();
    let native = storage.usage(Week, now).unwrap();
    let native = native.sources.iter().find(|s| s.acp_flavor.is_none()).unwrap();
    assert_eq!((native.provider_id.as_str(), native.count), ("ollama", 2));

    storage.delete_agent(&id).unwrap();
    let report = storage.usage(Week, now).unwrap();
    assert_eq!(report.total, 3);
    assert!(report.crew[0].name.starts_with("Koda"));
}
