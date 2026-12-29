mod common;

use common::{envelope, Harness};
use nomibot_core::*;
use nomibot_engine::EngineGatewayAdapter;
use nomibot_host_gateway::GatewayEnginePort;
use std::time::Duration;

fn export(h: &Harness, artifact_id: &str, who: &str, format: ArtifactExportFormat) -> Command {
    let _ = h;
    Command::ExportArtifact {
        artifact_id: artifact_id.into(),
        version: 1,
        participant_id: who.into(),
        participant_kind: ParticipantKind::OrganizationMember,
        format,
    }
}

#[tokio::test]
async fn text_previews_are_bounded_and_mask_secrets() {
    let h = Harness::new(&[]).await;
    let long = format!("# Brief\nkey sk-ant-abcdefghijklmnopqrstuv\n{}", "é".repeat(9_000));
    let artifact_id = h.document(&long).await;
    let snapshot = h
        .engine
        .query_snapshot(SnapshotQuery::ArtifactPreview {
            artifact_id,
            version: 1,
            participant_id: h.owner_id.clone(),
            participant_kind: ParticipantKind::OrganizationMember,
        })
        .unwrap();
    let SnapshotData::ArtifactPreview(preview) = snapshot.data else {
        panic!("expected a preview");
    };
    assert_eq!(preview.kind, ArtifactPreviewKind::Text);
    assert!(preview.truncated);
    let excerpt = preview.excerpt.unwrap();
    assert!(excerpt.starts_with("# Brief"));
    assert!(excerpt.chars().count() <= MAX_PREVIEW_CHARS);
    assert!(!excerpt.contains("sk-ant-"));
}

#[tokio::test]
async fn exporting_records_provenance_and_renders_safe_html() {
    let h = Harness::new(&[]).await;
    let artifact_id = h
        .document("# Hello <script>\n\n- one\n- **two**\n\n```\na < b\n```")
        .await;
    let result = h
        .run(export(&h, &artifact_id, &h.owner_id, ArtifactExportFormat::Html))
        .await
        .unwrap();
    let CommandResult::ArtifactExported { export, content } = result else {
        panic!("expected an export");
    };
    assert_eq!(export.file_name, "launch-brief-v1.html");
    assert_eq!(export.exported_by, h.owner_id);
    let html = String::from_utf8(content).unwrap();
    assert!(html.contains("<h1>Hello &lt;script&gt;</h1>"));
    assert!(html.contains("<li>one</li>"));
    assert!(html.contains("<strong>two</strong>"));
    assert!(html.contains("a &lt; b"));

    let snapshot = h
        .engine
        .query_snapshot(SnapshotQuery::ArtifactExports {
            artifact_id,
            participant_id: h.owner_id.clone(),
            participant_kind: ParticipantKind::OrganizationMember,
        })
        .unwrap();
    let SnapshotData::ArtifactExports(list) = snapshot.data else {
        panic!("expected exports");
    };
    assert_eq!(list.exports, vec![export]);
}

#[tokio::test]
async fn an_unapproved_review_blocks_export_until_a_person_approves() {
    let h = Harness::new(&[]).await;
    let artifact_id = h.document("draft").await;
    let CommandResult::ArtifactApproval { approval_id, .. } = h
        .run(Command::RequestArtifactApproval {
            artifact_id: artifact_id.clone(),
            version: 1,
            requester_id: "forge".into(),
            requester_kind: ParticipantKind::Agent,
        })
        .await
        .unwrap()
    else {
        panic!("expected an approval")
    };
    let blocked = h
        .run(export(&h, &artifact_id, &h.owner_id, ArtifactExportFormat::Original))
        .await;
    assert!(matches!(blocked, Err(CoreError::Conflict { .. })));

    h.run(Command::ResolveArtifactApproval {
        approval_id,
        reviewer_id: h.owner_id.clone(),
        reviewer_kind: ParticipantKind::OrganizationMember,
        decision: ArtifactApprovalDecision::Approve,
        note: None,
    })
    .await
    .unwrap();
    h.run(export(&h, &artifact_id, &h.owner_id, ArtifactExportFormat::Original))
        .await
        .unwrap();
}

#[tokio::test]
async fn project_roles_limit_writing_exporting_and_approving() {
    let h = Harness::new(&[]).await;
    h.add_member("viewer-1", "viewer");
    h.add_member("writer-1", "contributor");
    let artifact_id = h.document("draft").await;

    assert!(h
        .engine
        .storage
        .get_artifact(&artifact_id, "viewer-1", ParticipantKind::OrganizationMember)
        .unwrap()
        .is_some());
    let revise = |who: &str| Command::CreateArtifactVersion {
        artifact_id: artifact_id.clone(),
        participant_id: who.into(),
        participant_kind: ParticipantKind::OrganizationMember,
        media_type: "text/markdown".into(),
        content: b"next".to_vec(),
        provenance: ArtifactProvenance {
            execution_id: None,
            agent_id: None,
            capability: CapabilityId::DocumentCreate,
        },
        input_artifacts: vec![],
    };
    for denied in [
        revise("viewer-1"),
        export(&h, &artifact_id, "viewer-1", ArtifactExportFormat::Original),
    ] {
        assert!(matches!(
            h.run(denied).await,
            Err(CoreError::PermissionDenied { .. })
        ));
    }
    h.run(revise("writer-1")).await.unwrap();

    let CommandResult::ArtifactApproval { approval_id, .. } = h
        .run(Command::RequestArtifactApproval {
            artifact_id: artifact_id.clone(),
            version: 1,
            requester_id: "forge".into(),
            requester_kind: ParticipantKind::Agent,
        })
        .await
        .unwrap()
    else {
        panic!("expected an approval")
    };
    let denied = h
        .run(Command::ResolveArtifactApproval {
            approval_id,
            reviewer_id: "writer-1".into(),
            reviewer_kind: ParticipantKind::OrganizationMember,
            decision: ArtifactApprovalDecision::Approve,
            note: None,
        })
        .await;
    assert!(matches!(denied, Err(CoreError::PermissionDenied { .. })));
}

#[tokio::test]
async fn lineage_cannot_reference_a_project_the_author_has_not_joined() {
    let h = Harness::new(&[]).await;
    let private = h.document("private").await;
    let other_project = h.create_project("Other").await;
    h.run(Command::AddProjectAgent {
        project_id: other_project.clone(),
        agent_id: "scout".into(),
        role: "contributor".into(),
    })
    .await
    .unwrap();
    h.engine
        .storage
        .with_conn(|conn| {
            conn.execute("DELETE FROM project_agents WHERE project_id = ?1 AND agent_id = 'scout'", [&h.project_id])
                .unwrap();
            Ok(())
        })
        .unwrap();
    let result = h
        .run(Command::CreateArtifact {
            project_id: other_project,
            participant_id: "scout".into(),
            participant_kind: ParticipantKind::Agent,
            title: "Borrowed".into(),
            kind: ArtifactKind::Document,
            media_type: "text/plain".into(),
            content: b"x".to_vec(),
            provenance: ArtifactProvenance {
                execution_id: None,
                agent_id: None,
                capability: CapabilityId::DocumentCreate,
            },
            input_artifacts: vec![ArtifactInput {
                artifact_id: private,
                version: 1,
            }],
        })
        .await;
    assert!(matches!(result, Err(CoreError::PermissionDenied { .. })));
}

#[tokio::test]
async fn blob_recovery_removes_only_stale_unreferenced_files() {
    let h = Harness::new(&[]).await;
    let artifact_id = h.document("keep me").await;
    let root = h.engine.storage.data_dir().join("artifacts/sha256/aa");
    std::fs::create_dir_all(&root).unwrap();
    let orphan = root.join(format!("aa{}", "0".repeat(62)));
    let staged = root.join(".artifact-crashed.tmp");
    let unrelated = root.join("notes.txt");
    for path in [&orphan, &staged, &unrelated] {
        std::fs::write(path, b"left behind").unwrap();
    }

    let recent = h
        .engine
        .storage
        .collect_orphan_artifact_blobs(Duration::from_secs(3600))
        .unwrap();
    assert_eq!(recent, 0, "in-flight writes stay inside the grace period");
    assert_eq!(
        h.engine
            .storage
            .collect_orphan_artifact_blobs(Duration::ZERO)
            .unwrap(),
        2
    );
    assert!(!orphan.exists() && !staged.exists());
    assert!(unrelated.exists(), "files Nomi did not create are left alone");
    assert_eq!(
        h.engine
            .storage
            .read_artifact_version_content(
                &artifact_id,
                1,
                &h.owner_id,
                ParticipantKind::OrganizationMember
            )
            .unwrap(),
        b"keep me"
    );
}

#[tokio::test]
async fn paired_devices_can_only_act_as_the_local_owner() {
    let h = Harness::new(&[]).await;
    h.add_member("reviewer-1", "reviewer");
    let artifact_id = h.document("draft").await;
    let gateway = EngineGatewayAdapter(h.engine.clone());

    for (who, kind) in [
        ("reviewer-1", ParticipantKind::OrganizationMember),
        ("forge", ParticipantKind::Agent),
    ] {
        let read = Command::GetArtifactContent {
            artifact_id: artifact_id.clone(),
            version: 1,
            participant_id: who.into(),
            participant_kind: kind,
        };
        assert!(matches!(
            gateway.dispatch(envelope(read)).await,
            Err(CoreError::PermissionDenied { .. })
        ));
        let query = SnapshotQuery::ArtifactDetail {
            artifact_id: artifact_id.clone(),
            participant_id: who.into(),
            participant_kind: kind,
        };
        assert!(matches!(
            gateway.query(query).await,
            Err(CoreError::PermissionDenied { .. })
        ));
    }
    gateway
        .dispatch(envelope(export(
            &h,
            &artifact_id,
            &h.owner_id,
            ArtifactExportFormat::Original,
        )))
        .await
        .unwrap();
}
