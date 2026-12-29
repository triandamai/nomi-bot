use nomibot_core::*;
use nomibot_engine::{EngineConfig, NomiBotEngine};
use nomibot_llm::FakeLlmProvider;
use std::path::PathBuf;
use std::sync::Arc;

fn test_engine() -> Arc<NomiBotEngine> {
    let tmp = tempfile::tempdir().unwrap();
    let config = EngineConfig {
        host_id: "phase1-host".into(),
        host_name: "Nomi Phase 1".into(),
        data_dir: PathBuf::from(tmp.path()),
        listen_addr: "127.0.0.1:0".into(),
    };
    NomiBotEngine::open_in_memory_with_provider(
        config,
        Arc::new(FakeLlmProvider::from_texts(["unused"])),
    )
    .unwrap()
}

fn command(id: &str, command: Command) -> CommandEnvelope {
    CommandEnvelope {
        schema_version: CURRENT_COMMAND_SCHEMA_VERSION,
        command_id: id.into(),
        issued_at_ms: 1_000,
        host_id: None,
        command,
    }
}

#[tokio::test]
async fn artifact_commands_enforce_participant_context_and_return_bounded_metadata() {
    let engine = test_engine();
    let org = engine
        .dispatch_command(command(
            "artifact-org",
            Command::CreateOrganization {
                name: "Nomi".into(),
            },
        ))
        .await
        .unwrap();
    let CommandResult::Created {
        id: organization_id,
    } = org.result
    else {
        panic!("expected organization id");
    };
    let project = engine
        .dispatch_command(command(
            "artifact-project",
            Command::CreateProject {
                organization_id,
                department_id: None,
                name: "Artifacts".into(),
                description: "Artifact command coverage".into(),
            },
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: project_id } = project.result else {
        panic!("expected project id");
    };
    let owner_id = engine
        .storage
        .list_project_participants(&project_id)
        .unwrap()
        .into_iter()
        .find(|participant| participant.participant_kind == ParticipantKind::OrganizationMember)
        .unwrap()
        .participant_id;
    let created = engine
        .dispatch_command(command(
            "artifact-create",
            Command::CreateArtifact {
                project_id: project_id.clone(),
                participant_id: owner_id.clone(),
                participant_kind: ParticipantKind::OrganizationMember,
                title: "Brief".into(),
                kind: ArtifactKind::Document,
                media_type: "text/plain".into(),
                content: b"first draft".to_vec(),
                provenance: ArtifactProvenance {
                    execution_id: None,
                    agent_id: None,
                    capability: CapabilityId::DocumentCreate,
                },
                input_artifacts: vec![],
            },
        ))
        .await
        .unwrap();
    let CommandResult::ArtifactCreated {
        artifact_id,
        version,
    } = created.result
    else {
        panic!("expected artifact result");
    };
    assert_eq!(version, 1);
    let readback = engine
        .storage
        .read_artifact_version_content(
            &artifact_id,
            version,
            &owner_id,
            ParticipantKind::OrganizationMember,
        )
        .unwrap();
    assert_eq!(readback, b"first draft");
    let downloaded = engine
        .dispatch_command(command(
            "artifact-download",
            Command::GetArtifactContent {
                artifact_id: artifact_id.clone(),
                version,
                participant_id: owner_id.clone(),
                participant_kind: ParticipantKind::OrganizationMember,
            },
        ))
        .await
        .unwrap();
    let CommandResult::ArtifactContent {
        content,
        media_type,
        ..
    } = downloaded.result
    else {
        panic!("expected artifact content");
    };
    assert_eq!(content, b"first draft");
    assert_eq!(media_type, "text/plain");
    let denied_download = engine
        .dispatch_command(command(
            "artifact-download-denied",
            Command::GetArtifactContent {
                artifact_id: artifact_id.clone(),
                version,
                participant_id: "not-a-project-member".into(),
                participant_kind: ParticipantKind::OrganizationMember,
            },
        ))
        .await;
    assert!(matches!(
        denied_download,
        Err(CoreError::PermissionDenied { .. })
    ));

    let untrusted = engine
        .dispatch_command(command(
            "artifact-create-denied",
            Command::CreateArtifact {
                project_id: project_id.clone(),
                participant_id: "not-a-project-member".into(),
                participant_kind: ParticipantKind::OrganizationMember,
                title: "Should fail".into(),
                kind: ArtifactKind::Document,
                media_type: "text/plain".into(),
                content: b"no".to_vec(),
                provenance: ArtifactProvenance {
                    execution_id: None,
                    agent_id: None,
                    capability: CapabilityId::DocumentCreate,
                },
                input_artifacts: vec![],
            },
        ))
        .await;
    assert!(matches!(untrusted, Err(CoreError::PermissionDenied { .. })));

    let detail = engine
        .query_snapshot(SnapshotQuery::ArtifactDetail {
            artifact_id: artifact_id.clone(),
            participant_id: owner_id.clone(),
            participant_kind: ParticipantKind::OrganizationMember,
        })
        .unwrap();
    let SnapshotData::ArtifactDetail(detail) = detail.data else {
        panic!("expected artifact detail");
    };
    assert_eq!(detail.artifact.id, artifact_id);
    assert!(detail.approvals.is_empty());

    let request = engine
        .dispatch_command(command(
            "artifact-approval-request",
            Command::RequestArtifactApproval {
                artifact_id: artifact_id.clone(),
                version: 1,
                requester_id: owner_id.clone(),
                requester_kind: ParticipantKind::OrganizationMember,
            },
        ))
        .await
        .unwrap();
    let CommandResult::ArtifactApproval {
        approval_id,
        status,
    } = request.result
    else {
        panic!("expected approval result");
    };
    assert_eq!(status, ArtifactApprovalStatus::Pending);
    assert!(matches!(
        engine
            .dispatch_command(command(
                "self-review-denied",
                Command::ResolveArtifactApproval {
                    approval_id: approval_id.clone(),
                    reviewer_id: owner_id.clone(),
                    reviewer_kind: ParticipantKind::OrganizationMember,
                    decision: ArtifactApprovalDecision::Approve,
                    note: None,
                }
            ))
            .await,
        Err(CoreError::PermissionDenied { .. })
    ));
    let reviewer_id = "reviewer-member";
    engine
        .storage
        .with_conn_mut(|conn| {
            conn.execute(
                "INSERT INTO organization_members (organization_id, member_id, role, joined_at_ms)
             SELECT organization_id, ?2, 'member', 2 FROM projects WHERE id = ?1",
                rusqlite::params![project_id, reviewer_id],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    engine
        .storage
        .add_project_member(&project_id, reviewer_id, "reviewer", 3)
        .unwrap();
    let resolved = engine
        .dispatch_command(command(
            "artifact-review",
            Command::ResolveArtifactApproval {
                approval_id: approval_id.clone(),
                reviewer_id: reviewer_id.into(),
                reviewer_kind: ParticipantKind::OrganizationMember,
                decision: ArtifactApprovalDecision::Approve,
                note: Some("Checked the deliverable.".into()),
            },
        ))
        .await
        .unwrap();
    assert!(matches!(resolved.result, CommandResult::ArtifactApproval {
        approval_id: resolved_id,
        status: ArtifactApprovalStatus::Approved,
    } if resolved_id == approval_id));
    let approvals = engine
        .query_snapshot(SnapshotQuery::ArtifactApprovals {
            artifact_id,
            participant_id: reviewer_id.into(),
            participant_kind: ParticipantKind::OrganizationMember,
        })
        .unwrap();
    let SnapshotData::ArtifactApprovals(approvals) = approvals.data else {
        panic!("expected approval list");
    };
    assert_eq!(
        approvals.approvals[0].reviewer_id.as_deref(),
        Some(reviewer_id)
    );
}

#[tokio::test]
async fn organization_department_and_projects_round_trip_through_commands_and_snapshots() {
    let engine = test_engine();
    let created_org = engine
        .dispatch_command(command(
            "org-create",
            Command::CreateOrganization {
                name: "Nomi".into(),
            },
        ))
        .await
        .unwrap();
    let CommandResult::Created {
        id: organization_id,
    } = created_org.result
    else {
        panic!("expected organization id");
    };

    let created_department = engine
        .dispatch_command(command(
            "department-create",
            Command::CreateDepartment {
                organization_id: organization_id.clone(),
                name: "Engineering".into(),
                description: "Build Nomi".into(),
            },
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: department_id } = created_department.result else {
        panic!("expected department id");
    };
    engine
        .dispatch_command(command(
            "department-agent",
            Command::AddDepartmentAgent {
                department_id: department_id.clone(),
                agent_id: "atlas".into(),
            },
        ))
        .await
        .unwrap();

    let created_project = engine
        .dispatch_command(command(
            "project-create",
            Command::CreateProject {
                organization_id: organization_id.clone(),
                department_id: Some(department_id.clone()),
                name: "Build Nomi".into(),
                description: "Engineering project".into(),
            },
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: project_id } = created_project.result else {
        panic!("expected project id");
    };

    engine
        .dispatch_command(command(
            "project-context",
            Command::SetProjectContext {
                project_id: project_id.clone(),
                expected_revision: 0,
                content: "Rust execution engine".into(),
            },
        ))
        .await
        .unwrap();
    engine
        .dispatch_command(command(
            "project-agent",
            Command::AddProjectAgent {
                project_id: project_id.clone(),
                agent_id: "atlas".into(),
                role: "architect".into(),
            },
        ))
        .await
        .unwrap();

    let organizations = engine
        .query_snapshot(SnapshotQuery::OrganizationList)
        .unwrap();
    let SnapshotData::OrganizationList(organizations) = organizations.data else {
        panic!("expected organization list");
    };
    assert_eq!(organizations.organizations.len(), 1);
    assert_eq!(organizations.organizations[0].id, organization_id);

    let departments = engine
        .query_snapshot(SnapshotQuery::DepartmentList {
            organization_id: organization_id.clone(),
        })
        .unwrap();
    let SnapshotData::DepartmentList(departments) = departments.data else {
        panic!("expected department list");
    };
    assert_eq!(departments.departments[0].id, department_id);
    let department_detail = engine
        .query_snapshot(SnapshotQuery::DepartmentDetail {
            department_id: department_id.clone(),
        })
        .unwrap();
    let SnapshotData::DepartmentDetail(department_detail) = department_detail.data else {
        panic!("expected department detail");
    };
    assert!(department_detail
        .participants
        .iter()
        .any(|participant| participant.participant_kind == ParticipantKind::OrganizationMember));
    assert!(department_detail
        .participants
        .iter()
        .any(|participant| participant.participant_id == "atlas"
            && participant.participant_kind == ParticipantKind::Agent));

    let projects = engine
        .query_snapshot(SnapshotQuery::ProjectList {
            organization_id: organization_id.clone(),
        })
        .unwrap();
    let SnapshotData::ProjectList(projects) = projects.data else {
        panic!("expected project list");
    };
    assert_eq!(projects.projects.len(), 1);

    let detail = engine
        .query_snapshot(SnapshotQuery::ProjectDetail { project_id })
        .unwrap();
    let SnapshotData::ProjectDetail(detail) = detail.data else {
        panic!("expected project detail");
    };
    assert_eq!(detail.context.content, "Rust execution engine");
    assert!(detail.participants.iter().any(|participant| {
        participant.participant_id == "atlas"
            && participant.participant_kind == ParticipantKind::Agent
    }));
    assert!(detail
        .participants
        .iter()
        .any(|participant| participant.participant_kind == ParticipantKind::OrganizationMember));
    assert!(engine
        .storage
        .events_after(0, 20)
        .unwrap()
        .iter()
        .all(|event| event.schema_version == CURRENT_EVENT_SCHEMA_VERSION));
}
