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
