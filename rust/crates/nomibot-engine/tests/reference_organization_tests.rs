mod common;

use common::Harness;
use nomibot_core::*;

async fn install(h: &Harness) -> String {
    h.create(Command::InstallReferenceOrganization {
        name: "Example Co".into(),
    })
    .await
}

fn project(h: &Harness, organization_id: &str, name: &str) -> Project {
    h.engine
        .storage
        .list_projects(organization_id)
        .unwrap()
        .into_iter()
        .find(|p| p.name == name)
        .unwrap()
}

fn plans(h: &Harness, project_id: &str) -> Vec<Task> {
    h.tasks(project_id)
        .into_iter()
        .filter(|t| t.parent_task_id.is_none())
        .collect()
}

#[tokio::test]
async fn the_example_has_departments_crews_and_plans_that_wait_for_a_person() {
    let h = Harness::new(&["must not be used"]).await;
    let agents_before = h.engine.storage.list_agents().unwrap();
    let id = install(&h).await;
    let mut departments: Vec<String> = h
        .engine
        .storage
        .list_departments(&id)
        .unwrap()
        .into_iter()
        .map(|d| d.name)
        .collect();
    departments.sort();
    assert_eq!(departments, ["Creative", "Engineering", "Marketing", "Product"]);
    for name in ["Build a product", "Launch a product"] {
        let project = project(&h, &id, name);
        let plans = plans(&h, &project.id);
        assert!(!plans.is_empty());
        assert!(plans.iter().all(|t| t.status == TaskStatus::Pending));
    }
    assert_eq!(h.drain().await, 0, "installing must not spend anything");

    for agent in h.engine.storage.list_agents().unwrap() {
        if agents_before.iter().any(|a| a.id == agent.id) {
            continue;
        }
        assert_eq!(agent.permission_level, PermissionLevel::Confined);
        assert!(agent.enabled_tools.is_empty() && agent.enabled_mcp_servers.is_empty());
        assert!(!contains_probable_secret(&agent.system_soul));
    }
    assert!(h.engine.storage.list_memories(None, None, 100).unwrap().is_empty());
}

#[tokio::test]
async fn the_build_demo_finishes_after_a_restart() {
    let h = Harness::on_disk(&["Research", "# Backlog"]).await;
    let id = install(&h).await;
    let build = project(&h, &id, "Build a product");
    let plan = plans(&h, &build.id).remove(0);
    h.run(Command::StartTaskPlan {
        task_id: plan.id.clone(),
    })
    .await
    .unwrap();
    for _ in 0..2 {
        h.engine
            .run_next_execution("before", 60_000)
            .await
            .unwrap()
            .unwrap();
    }
    let h = h.restart(&["Reviewed"; 20]);
    h.drain().await;
    assert_eq!(
        h.engine.storage.get_task(&plan.id).unwrap().unwrap().status,
        TaskStatus::Succeeded
    );
    let artifacts = h
        .engine
        .storage
        .list_project_artifacts(&build.id, &h.owner_id, ParticipantKind::OrganizationMember)
        .unwrap();
    assert!(!artifacts.is_empty());

    // Agents outside the project cannot see its work.
    assert!(h
        .engine
        .storage
        .list_project_artifacts(&build.id, "atlas", ParticipantKind::Agent)
        .is_err());
}

#[tokio::test]
async fn a_plan_that_needs_an_unconnected_account_does_not_start() {
    let h = Harness::new(&["unused"]).await;
    h.run(Command::UpdateStudioSettings {
        settings: StudioSettings {
            image_provider_id: "not-connected".into(),
            ..StudioSettings::default()
        },
    })
    .await
    .unwrap();
    let id = install(&h).await;
    let launch = project(&h, &id, "Launch a product");
    let video = plans(&h, &launch.id)
        .into_iter()
        .find(|t| t.title.contains("video"))
        .unwrap();
    let result = h
        .run(Command::StartTaskPlan {
            task_id: video.id.clone(),
        })
        .await;
    assert!(matches!(result, Err(CoreError::Validation { .. })));
    assert_eq!(
        h.engine.storage.get_task(&video.id).unwrap().unwrap().status,
        TaskStatus::Pending
    );
}

#[tokio::test]
async fn removing_the_example_leaves_everything_else_alone() {
    let h = Harness::new(&[]).await;
    h.document("# Mine").await;
    let before = h.engine.storage.list_agents().unwrap().len();
    let id = install(&h).await;
    assert!(h.engine.storage.list_agents().unwrap().len() > before);
    h.run(Command::DeleteOrganization {
        organization_id: id.clone(),
        remove_unused_crew: true,
    })
    .await
    .unwrap();
    let organizations = h.engine.storage.list_organizations().unwrap();
    assert_eq!(organizations.len(), 1);
    assert_eq!(organizations[0].id, h.organization_id);
    assert_eq!(h.engine.storage.list_agents().unwrap().len(), before);
    assert_eq!(
        h.engine
            .storage
            .list_project_artifacts(
                &h.project_id,
                &h.owner_id,
                ParticipantKind::OrganizationMember
            )
            .unwrap()
            .len(),
        1
    );
    assert!(h
        .run(Command::DeleteOrganization {
            organization_id: id,
            remove_unused_crew: true,
        })
        .await
        .is_err());
}

#[tokio::test]
async fn crew_still_used_elsewhere_survives_removal() {
    let h = Harness::new(&[]).await;
    h.run(Command::InstallStudioCrew {
        project_id: h.project_id.clone(),
    })
    .await
    .unwrap();
    let before = h
        .engine
        .storage
        .list_project_participants(&h.project_id)
        .unwrap()
        .len();
    let id = install(&h).await;
    h.run(Command::DeleteOrganization {
        organization_id: id,
        remove_unused_crew: true,
    })
    .await
    .unwrap();
    let after = h
        .engine
        .storage
        .list_project_participants(&h.project_id)
        .unwrap();
    assert_eq!(after.len(), before);
}
