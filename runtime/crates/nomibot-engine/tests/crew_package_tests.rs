mod common;

use common::Harness;
use nomibot_core::*;
use nomibot_plugins::package_digest;
use serde_json::Value;

fn publish(h: &Harness, version: &str) -> Command {
    Command::PublishCrew {
        project_id: h.project_id.clone(),
        slug: "launch-crew".into(),
        name: "Launch Crew".into(),
        version: version.into(),
        description: "Three helpers".into(),
        plan_task_ids: vec![],
        based_on: None,
    }
}

/// A project with one agent whose role and settings are worth stealing.
async fn publisher() -> Harness {
    let h = Harness::new(&[]).await;
    let project_id = h.create_project("Source").await;
    let mut atlas = h.engine.storage.get_agent("atlas").unwrap().unwrap();
    atlas.permission_level = PermissionLevel::FullAccess;
    atlas.enabled_tools = vec!["shell".into()];
    atlas.provider_id = "my-private-account".into();
    h.engine.storage.upsert_agent(&atlas).unwrap();
    h.run(Command::UpsertMemory {
        draft: MemoryDraft {
            id: None,
            scope: MemoryScopeKind::Agent,
            scope_id: Some("atlas".into()),
            pinned: false,
            kind: MemoryKind::Fact,
            content: "My salary is private".into(),
        },
    })
    .await
    .unwrap();
    h.run(Command::AddProjectAgent {
        project_id: project_id.clone(),
        agent_id: "atlas".into(),
        role: "coordinator".into(),
    })
    .await
    .unwrap();
    Harness { project_id, ..h }
}

async fn published(h: &Harness, version: &str) -> String {
    match h.run(publish(h, version)).await.unwrap() {
        CommandResult::ExportedJson { payload } => payload.to_string(),
        other => panic!("expected a package, got {other:?}"),
    }
}

async fn import(h: &Harness, package: &str) -> Result<CommandResult, CoreError> {
    h.run(Command::ImportCrewPackage {
        package: package.into(),
    })
    .await
}

fn catalog(h: &Harness, search: Option<&str>) -> Vec<CrewCatalogEntry> {
    match h
        .engine
        .query_snapshot(SnapshotQuery::CrewCatalog {
            search: search.map(Into::into),
        })
        .unwrap()
        .data
    {
        SnapshotData::CrewCatalog(snapshot) => snapshot.entries,
        _ => panic!("wrong snapshot"),
    }
}

/// Changes the manifest and, unless told otherwise, fixes the digest so only the signature is wrong.
fn tamper(package: &str, from: &str, to: &str) -> String {
    let mut value: Value = serde_json::from_str(package).unwrap();
    let manifest = value["manifest"].as_str().unwrap().replace(from, to);
    value["digest"] = package_digest(&manifest).into();
    value["manifest"] = manifest.into();
    value.to_string()
}

#[tokio::test]
async fn shared_crews_carry_no_accounts_memory_or_permissions() {
    let source = publisher().await;
    let package = published(&source, "1.0.0").await;
    for private in [
        "my-private-account",
        "salary",
        "shell",
        "full_access",
        "workspace",
    ] {
        assert!(!package.contains(private), "leaked {private}");
    }

    let h = Harness::new(&[]).await;
    let project_id = h.create_project("Target").await;
    let CommandResult::Created { id: digest } = import(&h, &package).await.unwrap() else {
        panic!()
    };
    h.run(Command::InstallCrewPackage {
        digest: digest.clone(),
        project_id: project_id.clone(),
    })
    .await
    .unwrap();
    let agent_id = h
        .engine
        .storage
        .list_project_participants(&project_id)
        .unwrap()
        .into_iter()
        .find(|p| p.role == "coordinator")
        .unwrap()
        .participant_id;
    let agent = h.engine.storage.get_agent(&agent_id).unwrap().unwrap();
    assert_ne!(agent_id, "atlas");
    assert_eq!(agent.permission_level, PermissionLevel::Confined);
    assert!(agent.enabled_tools.is_empty() && agent.enabled_mcp_servers.is_empty());
    let entry = catalog(&h, Some("LAUNCH")).remove(0);
    assert_eq!(entry.installed_project_ids, [project_id]);
    assert!(!entry.is_mine);
}

#[tokio::test]
async fn changed_or_forged_packages_are_refused() {
    let source = publisher().await;
    let package = published(&source, "1.0.0").await;
    let h = Harness::new(&[]).await;

    assert!(import(&h, &tamper(&package, "Three", "Four"))
        .await
        .is_err());
    let mut value: Value = serde_json::from_str(&package).unwrap();
    value["publisher"] = "00".repeat(32).into();
    assert!(import(&h, &value.to_string()).await.is_err());
    value["publisher"] = "zz".into();
    assert!(import(&h, &value.to_string()).await.is_err());
    let mut extra: Value = serde_json::from_str(&package).unwrap();
    extra["permissions"] = "all".into();
    assert!(import(&h, &extra.to_string()).await.is_err());
    assert!(import(&h, "not json").await.is_err());
    assert!(catalog(&h, None).is_empty());
    import(&h, &package).await.unwrap();
}

#[test]
fn hostile_or_incompatible_manifests_are_refused_even_when_signed() {
    let valid = serde_json::json!({
        "format": "nomi.crew", "schema_version": 1, "publisher": "ab", "slug": "a", "name": "A",
        "version": "1.0.0", "description": "", "min_app_version": "0.1.0",
        "agents": [{"role": "writer", "name": "W", "title": "", "avatar_seed": "w",
                    "accent_color": "#112233", "instructions": "Write."}],
        "plans": [], "based_on": null
    });
    assert!(CrewPackage::parse(&valid.to_string(), "0.1.0").is_ok());
    let refused = |path: &str, value: Value| {
        let mut manifest = valid.clone();
        *manifest.pointer_mut(path).unwrap() = value;
        CrewPackage::parse(&manifest.to_string(), "0.1.0")
            .unwrap_err()
            .user_message()
            .to_owned()
    };
    assert!(refused("/schema_version", 2.into()).contains("newer"));
    assert!(refused("/min_app_version", "9.0.0".into()).contains("9.0.0"));
    refused("/slug", "../../etc".into());
    refused("/version", "1.0".into());
    refused("/agents", serde_json::json!([]));
    refused("/agents/0/accent_color", "red;}".into());
    refused("/agents/0/instructions", "hidden \u{202e} text".into());
    refused("/agents/0/instructions", "tag \u{e0041}".into());
    refused(
        "/agents/0/instructions",
        format!("sk-ant-api03-{}", "a".repeat(40)).into(),
    );
    refused("/agents/0/instructions", "x".repeat(30_000).into());
    refused(
        "/plans",
        serde_json::json!([{"title": "P", "description": "", "steps": [{
            "key": "a", "title": "A", "description": "", "priority": "normal",
            "role": "nobody", "depends_on": [], "deliverable": null}]}]),
    );

    let mut with_tools = valid.clone();
    with_tools["agents"][0]["enabled_tools"] = serde_json::json!(["shell"]);
    assert!(CrewPackage::parse(&with_tools.to_string(), "0.1.0").is_err());
}

#[tokio::test]
async fn versions_only_move_forward_and_history_is_kept() {
    let h = publisher().await;
    published(&h, "1.0.0").await;
    assert!(h.run(publish(&h, "1.0.0")).await.is_err());
    assert!(h.run(publish(&h, "0.9.0")).await.is_err());
    published(&h, "1.0.10").await;
    published(&h, "1.0.11").await;
    let versions: Vec<String> = catalog(&h, None).into_iter().map(|e| e.version).collect();
    assert_eq!(versions, ["1.0.11", "1.0.10", "1.0.0"]);
    assert!(catalog(&h, Some("nothing like this")).is_empty());
}

#[tokio::test]
async fn remixes_credit_their_source_and_get_their_own_signature() {
    let source = publisher().await;
    let original = published(&source, "1.0.0").await;
    let h = Harness::new(&[]).await;
    let project_id = h.create_project("Remix").await;
    let CommandResult::Created { id: digest } = import(&h, &original).await.unwrap() else {
        panic!()
    };
    h.run(Command::InstallCrewPackage {
        digest: digest.clone(),
        project_id: project_id.clone(),
    })
    .await
    .unwrap();
    let h = Harness { project_id, ..h };
    let remix = published(&h, "0.1.0").await;
    let remix: SignedCrewPackage = serde_json::from_str(&remix).unwrap();
    let original: SignedCrewPackage = serde_json::from_str(&original).unwrap();
    assert_ne!(remix.publisher, original.publisher);
    let manifest = CrewPackage::parse(&remix.manifest, "9.9.9").unwrap();
    assert_eq!(manifest.based_on.unwrap().digest, digest);
}

#[tokio::test]
async fn a_new_version_updates_its_own_agents_but_never_someone_elses() {
    let source = publisher().await;
    let first = published(&source, "1.0.0").await;
    let mut atlas = source.engine.storage.get_agent("atlas").unwrap().unwrap();
    atlas.system_soul = "Better instructions.".into();
    source.engine.storage.upsert_agent(&atlas).unwrap();
    let second = published(&source, "1.1.0").await;

    let h = Harness::new(&[]).await;
    let project_id = h.create_project("Target").await;
    let mut agents = Vec::new();
    for package in [&first, &second] {
        let CommandResult::Created { id: digest } = import(&h, package).await.unwrap() else {
            panic!()
        };
        let install = Command::InstallCrewPackage {
            digest,
            project_id: project_id.clone(),
        };
        h.run(install).await.unwrap();
        agents.push(
            h.engine
                .storage
                .list_project_participants(&project_id)
                .unwrap()
                .into_iter()
                .find(|p| p.role == "coordinator")
                .unwrap()
                .participant_id,
        );
    }
    assert_eq!(agents[0], agents[1]);
    let updated = h.engine.storage.get_agent(&agents[0]).unwrap().unwrap();
    assert_eq!(updated.system_soul, "Better instructions.");

    let taken = h.create_project("Taken").await;
    h.run(Command::AddProjectAgent {
        project_id: taken.clone(),
        agent_id: "forge".into(),
        role: "coordinator".into(),
    })
    .await
    .unwrap();
    let digest = catalog(&h, None)[0].digest.clone();
    assert!(h
        .run(Command::InstallCrewPackage {
            digest,
            project_id: taken,
        })
        .await
        .is_err());
}

#[tokio::test]
async fn packaged_plans_arrive_waiting_with_the_new_agents_assigned() {
    let h = publisher().await;
    let plan_id = h
        .create(Command::CreateTaskPlan {
            project_id: h.project_id.clone(),
            plan: TaskPlanDraft {
                title: "Write and check".into(),
                description: String::new(),
                steps: ["draft", "check"]
                    .iter()
                    .enumerate()
                    .map(|(i, key)| TaskPlanStep {
                        key: (*key).into(),
                        title: (*key).into(),
                        description: String::new(),
                        priority: TaskPriority::Normal,
                        assignee: Some(TaskAssignee {
                            participant_id: "atlas".into(),
                            participant_kind: ParticipantKind::Agent,
                        }),
                        depends_on: (i > 0).then(|| "draft".to_owned()).into_iter().collect(),
                        deliverable: None,
                    })
                    .collect(),
            },
            start: false,
        })
        .await;
    let mut command = publish(&h, "1.0.0");
    if let Command::PublishCrew { plan_task_ids, .. } = &mut command {
        plan_task_ids.push(plan_id);
    }
    h.run(command).await.unwrap();
    let target = h.create_project("Target").await;
    h.run(Command::InstallCrewPackage {
        digest: catalog(&h, None)[0].digest.clone(),
        project_id: target.clone(),
    })
    .await
    .unwrap();
    let tasks = h.tasks(&target);
    assert_eq!(tasks.len(), 3);
    assert!(tasks.iter().all(|t| t.status == TaskStatus::Pending));
    let check = tasks.iter().find(|t| t.title == "check").unwrap();
    assert_ne!(check.assignee.as_ref().unwrap().participant_id, "atlas");
    assert_eq!(
        h.engine
            .storage
            .list_task_dependencies(&check.id)
            .unwrap()
            .len(),
        1
    );
}
