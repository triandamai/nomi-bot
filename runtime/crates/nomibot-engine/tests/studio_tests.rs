mod common;

use async_trait::async_trait;
use common::Harness;
use nomibot_core::*;
use nomibot_plugins::{ProductionAdapter, ProductionOutput, ProductionRequest};
use std::sync::{Arc, Mutex};

fn agent(id: &str) -> Option<TaskAssignee> {
    Some(TaskAssignee {
        participant_id: id.into(),
        participant_kind: ParticipantKind::Agent,
    })
}

fn step(key: &str, depends_on: &[&str]) -> TaskPlanStep {
    TaskPlanStep {
        key: key.into(),
        title: format!("Step {key}"),
        description: String::new(),
        priority: TaskPriority::Normal,
        assignee: agent("atlas"),
        depends_on: depends_on.iter().map(|s| s.to_string()).collect(),
        deliverable: None,
    }
}

fn document(title: &str) -> DeliverableSpec {
    DeliverableSpec {
        kind: ArtifactKind::Document,
        capability: CapabilityId::DocumentCreate,
        title: title.into(),
        request_review: false,
        revises_step: None,
        revises_artifact_id: None,
    }
}

fn plan(h: &Harness, steps: Vec<TaskPlanStep>, start: bool) -> Command {
    Command::CreateTaskPlan {
        project_id: h.project_id.clone(),
        plan: TaskPlanDraft {
            title: "Plan".into(),
            description: String::new(),
            steps,
        },
        start,
    }
}

fn status(h: &Harness, id: &str) -> TaskStatus {
    h.engine.storage.get_task(id).unwrap().unwrap().status
}

fn artifacts(h: &Harness, project_id: &str) -> Vec<Artifact> {
    h.engine
        .storage
        .list_project_artifacts(project_id, &h.owner_id, ParticipantKind::OrganizationMember)
        .unwrap()
}

fn content(h: &Harness, id: &str, version: u64) -> Vec<u8> {
    h.engine
        .storage
        .read_artifact_version_content(
            id,
            version,
            &h.owner_id,
            ParticipantKind::OrganizationMember,
        )
        .unwrap()
}

#[tokio::test]
async fn plans_reject_unknown_and_circular_dependencies_without_saving_anything() {
    let h = Harness::new(&[]).await;
    for steps in [
        vec![],
        vec![step("a", &["missing"])],
        vec![step("a", &["b"]), step("b", &["a"])],
        vec![step("a", &[]), step("a", &[])],
    ] {
        assert!(matches!(
            h.run(plan(&h, steps, true)).await,
            Err(CoreError::Validation { .. })
        ));
    }
    let mut outsider = step("b", &["a"]);
    outsider.assignee = agent("nobody");
    assert!(h
        .run(plan(&h, vec![step("a", &[]), outsider], true))
        .await
        .is_err());
    assert!(
        h.tasks(&h.project_id).is_empty(),
        "a failed plan leaves no tasks"
    );
}

#[tokio::test]
async fn a_plan_waits_for_start_then_completes_itself() {
    let h = Harness::new(&["first result", "second result"]).await;
    let id = h
        .create(plan(&h, vec![step("a", &[]), step("b", &["a"])], false))
        .await;
    assert_eq!(status(&h, &id), TaskStatus::Pending);
    assert_eq!(h.drain().await, 0);

    h.run(Command::StartTaskPlan {
        task_id: id.clone(),
    })
    .await
    .unwrap();
    assert_eq!(h.drain().await, 2);
    assert_eq!(status(&h, &id), TaskStatus::Succeeded);
}

#[tokio::test]
async fn a_failed_step_fails_the_plan_and_cancels_the_rest() {
    // With no scripted replies the first step's model call fails for good.
    let h = Harness::new(&[]).await;
    let id = h
        .create(plan(&h, vec![step("a", &[]), step("b", &["a"])], true))
        .await;
    h.drain().await;
    assert_eq!(status(&h, &id), TaskStatus::Failed);
    let children = h.engine.storage.list_task_children(&id).unwrap();
    let by_title = |t: &str| children.iter().find(|c| c.title == t).unwrap().status;
    assert_eq!(by_title("Step a"), TaskStatus::Failed);
    assert_eq!(by_title("Step b"), TaskStatus::Cancelled);
}

#[tokio::test]
async fn deliverables_become_versioned_artifacts_with_lineage_and_review() {
    let h = Harness::new(&["# Draft", "Tighten the intro.", "# Final"]).await;
    let mut draft = step("draft", &[]);
    draft.deliverable = Some(document("Launch post"));
    let review = step("review", &["draft"]);
    let mut finish = step("final", &["draft", "review"]);
    finish.deliverable = Some(DeliverableSpec {
        request_review: true,
        revises_step: Some("draft".into()),
        ..document("Launch post")
    });
    h.create(plan(&h, vec![draft, review, finish], true)).await;
    assert_eq!(h.drain().await, 3);

    let list = artifacts(&h, &h.project_id);
    assert_eq!(list.len(), 1);
    let artifact = &list[0];
    assert_eq!(artifact.current_version, 2);
    assert_eq!(content(&h, &artifact.id, 1), b"# Draft");
    assert_eq!(content(&h, &artifact.id, 2), b"# Final");
    let latest = h
        .engine
        .storage
        .get_artifact_version(
            &artifact.id,
            2,
            &h.owner_id,
            ParticipantKind::OrganizationMember,
        )
        .unwrap()
        .unwrap();
    assert_eq!(latest.provenance.agent_id.as_deref(), Some("atlas"));
    assert!(latest.provenance.execution_id.is_some());
    assert_eq!(
        latest.input_artifacts,
        vec![ArtifactInput {
            artifact_id: artifact.id.clone(),
            version: 1
        }]
    );
    let approvals = h
        .engine
        .storage
        .list_artifact_approvals(
            &artifact.id,
            &h.owner_id,
            ParticipantKind::OrganizationMember,
        )
        .unwrap();
    assert_eq!(approvals.len(), 1);
    assert_eq!(approvals[0].status, ArtifactApprovalStatus::Pending);
}

#[tokio::test]
async fn agents_receive_project_context_and_earlier_results_as_reference_material() {
    let provider = Arc::new(nomibot_llm::FakeLlmProvider::from_texts([
        "The audience is indie developers.",
        "done",
    ]));
    let h = Harness::with_provider(provider.clone()).await;
    let project = h.engine.storage.get_project_context(&h.project_id).unwrap();
    h.run(Command::SetProjectContext {
        project_id: h.project_id.clone(),
        expected_revision: project.revision,
        content: "Ship in March.".into(),
    })
    .await
    .unwrap();
    h.create(plan(&h, vec![step("a", &[]), step("b", &["a"])], true))
        .await;
    h.drain().await;
    let last = format!("{:?}", provider.requests().last().unwrap());
    assert!(last.contains("Ship in March."));
    assert!(last.contains("The audience is indie developers."));
}

#[tokio::test]
async fn work_in_one_project_never_sees_another_projects_context_or_results() {
    let provider = Arc::new(nomibot_llm::FakeLlmProvider::from_texts([
        "Alpha result.",
        "Beta result.",
    ]));
    let h = Harness::with_provider(provider.clone()).await;
    let first = h.project_id.clone();
    let second = h.create_project("Second").await;
    h.run(Command::AddProjectAgent {
        project_id: second.clone(),
        agent_id: "atlas".into(),
        role: "coordinator".into(),
    })
    .await
    .unwrap();
    for (project_id, content) in [(&first, "Alpha secret."), (&second, "Beta plan.")] {
        h.run(Command::SetProjectContext {
            project_id: project_id.clone(),
            expected_revision: 0,
            content: content.into(),
        })
        .await
        .unwrap();
    }
    // The same agent does both, one after the other.
    for project_id in [&first, &second] {
        let id = h
            .create(Command::CreateTaskPlan {
                project_id: project_id.clone(),
                plan: TaskPlanDraft {
                    title: "Plan".into(),
                    description: String::new(),
                    steps: vec![step("a", &[])],
                },
                start: true,
            })
            .await;
        h.drain().await;
        assert_eq!(status(&h, &id), TaskStatus::Succeeded);
    }
    let requests = provider.requests();
    assert_eq!(requests.len(), 2);
    assert!(format!("{:?}", requests[0]).contains("Alpha secret."));
    let second_request = format!("{:?}", requests[1]);
    assert!(second_request.contains("Beta plan."));
    assert!(!second_request.contains("Alpha"));
}

struct RecordingAdapter(CapabilityId, Arc<Mutex<Vec<ProductionRequest>>>);

#[async_trait]
impl ProductionAdapter for RecordingAdapter {
    fn capability(&self) -> CapabilityId {
        self.0
    }
    fn unavailable_reason(&self) -> Option<String> {
        None
    }
    async fn produce(&self, request: ProductionRequest) -> Result<ProductionOutput, CoreError> {
        self.1.lock().unwrap().push(request);
        let media_type = match self.0 {
            CapabilityId::ImageGenerate => "image/png",
            CapabilityId::AudioGenerate => "audio/mpeg",
            _ => "video/mp4",
        };
        Ok(ProductionOutput {
            media_type: media_type.into(),
            content: self.0.as_str().as_bytes().to_vec(),
        })
    }
}

fn install_fake_media(h: &Harness) -> Arc<Mutex<Vec<ProductionRequest>>> {
    let calls = Arc::new(Mutex::new(Vec::new()));
    for capability in [
        CapabilityId::ImageGenerate,
        CapabilityId::AudioGenerate,
        CapabilityId::VideoGenerate,
    ] {
        h.engine
            .production
            .register(Arc::new(RecordingAdapter(capability, calls.clone())));
    }
    calls
}

#[tokio::test]
async fn studio_produces_every_deliverable_category() {
    let replies: Vec<String> = (0..80).map(|i| format!("# Reply {i}\n\nBody")).collect();
    let replies: Vec<&str> = replies.iter().map(String::as_str).collect();
    let h = Harness::new(&replies).await;
    let calls = install_fake_media(&h);
    h.run(Command::InstallStudioCrew {
        project_id: h.project_id.clone(),
    })
    .await
    .unwrap();
    for (kind, media_type) in [
        (ArtifactKind::Document, "text/markdown"),
        (ArtifactKind::Presentation, "text/html"),
        (ArtifactKind::Image, "image/png"),
        (ArtifactKind::Audio, "audio/mpeg"),
        (ArtifactKind::Video, "video/mp4"),
        (ArtifactKind::SocialContent, "text/markdown"),
        (ArtifactKind::Campaign, "text/markdown"),
    ] {
        let title = format!("{kind:?} work");
        let id = h
            .create(Command::StartStudioProduction {
                project_id: h.project_id.clone(),
                kind,
                title: title.clone(),
                brief: "Introduce Nomi.".into(),
            })
            .await;
        h.drain().await;
        assert_eq!(status(&h, &id), TaskStatus::Succeeded, "{kind:?}");
        let artifact = artifacts(&h, &h.project_id)
            .into_iter()
            .find(|a| a.kind == kind && a.title == title)
            .unwrap_or_else(|| panic!("{kind:?} was not produced"));
        let version = h
            .engine
            .storage
            .get_artifact_version(
                &artifact.id,
                artifact.current_version,
                &h.owner_id,
                ParticipantKind::OrganizationMember,
            )
            .unwrap()
            .unwrap();
        assert_eq!(version.media_type, media_type);
        let approvals = h
            .engine
            .storage
            .list_artifact_approvals(
                &artifact.id,
                &h.owner_id,
                ParticipantKind::OrganizationMember,
            )
            .unwrap();
        assert_eq!(
            approvals.last().unwrap().version,
            artifact.current_version,
            "a person reviews the final {kind:?}"
        );
    }
    let calls = calls.lock().unwrap();
    let video = calls
        .iter()
        .find(|request| request.capability == CapabilityId::VideoGenerate)
        .unwrap();
    let types: Vec<&str> = video.inputs.iter().map(|i| i.media_type.as_str()).collect();
    assert!(types.contains(&"image/png") && types.contains(&"audio/mpeg"));
}

#[tokio::test]
async fn studio_explains_a_missing_media_connection_before_any_agent_runs() {
    let h = Harness::new(&["unused"]).await;
    h.run(Command::InstallStudioCrew {
        project_id: h.project_id.clone(),
    })
    .await
    .unwrap();
    h.run(Command::UpdateStudioSettings {
        settings: StudioSettings {
            image_provider_id: "not-connected".into(),
            ..StudioSettings::default()
        },
    })
    .await
    .unwrap();
    let result = h
        .run(Command::StartStudioProduction {
            project_id: h.project_id.clone(),
            kind: ArtifactKind::Image,
            title: "Poster".into(),
            brief: "A poster".into(),
        })
        .await;
    assert!(matches!(result, Err(CoreError::Validation { .. })));
    assert!(h.tasks(&h.project_id).is_empty());
}

#[tokio::test]
async fn installing_the_studio_crew_twice_adds_nobody() {
    let h = Harness::new(&[]).await;
    let install = Command::InstallStudioCrew {
        project_id: h.project_id.clone(),
    };
    h.run(install.clone()).await.unwrap();
    let count = |h: &Harness| {
        h.engine
            .storage
            .list_project_participants(&h.project_id)
            .unwrap()
            .len()
    };
    let first = count(&h);
    assert_eq!(first, 1 + 3 + 8);
    h.run(install).await.unwrap();
    assert_eq!(count(&h), first);
}

#[tokio::test]
async fn requested_changes_become_a_new_version_from_the_same_agent() {
    let h = Harness::new(&["# Better"]).await;
    let artifact_id = h.document("# First").await;
    let task_id = h
        .create(Command::RequestArtifactRevision {
            artifact_id: artifact_id.clone(),
            participant_id: h.owner_id.clone(),
            participant_kind: ParticipantKind::OrganizationMember,
            feedback: "Make it better.".into(),
        })
        .await;
    h.drain().await;
    assert_eq!(status(&h, &task_id), TaskStatus::Succeeded);
    assert_eq!(content(&h, &artifact_id, 2), b"# Better");
}

struct SlowAdapter;

#[async_trait]
impl ProductionAdapter for SlowAdapter {
    fn capability(&self) -> CapabilityId {
        CapabilityId::DocumentCreate
    }
    fn unavailable_reason(&self) -> Option<String> {
        None
    }
    async fn produce(&self, _: ProductionRequest) -> Result<ProductionOutput, CoreError> {
        tokio::time::sleep(std::time::Duration::from_millis(900)).await;
        Ok(ProductionOutput {
            media_type: "text/markdown".into(),
            content: b"slow".to_vec(),
        })
    }
}

#[tokio::test]
async fn work_that_outlives_its_lease_keeps_the_lease() {
    let h = Harness::new(&["draft"]).await;
    h.engine.production.register(Arc::new(SlowAdapter));
    let mut only = step("a", &[]);
    only.deliverable = Some(document("Slow"));
    let id = h.create(plan(&h, vec![only], true)).await;
    h.engine
        .run_next_execution("worker", 300)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status(&h, &id), TaskStatus::Succeeded);
}

#[tokio::test]
async fn a_restart_after_saving_finishes_without_a_second_artifact() {
    // No replies are scripted, so asking the model again would fail the task.
    let h = Harness::new(&[]).await;
    let mut only = step("a", &[]);
    only.deliverable = Some(document("Once"));
    let id = h.create(plan(&h, vec![only], true)).await;
    let attempt = h
        .engine
        .claim_next_execution("claim", "crashed", 1)
        .unwrap()
        .unwrap();
    h.run(Command::CreateArtifact {
        project_id: h.project_id.clone(),
        participant_id: "atlas".into(),
        participant_kind: ParticipantKind::Agent,
        title: "Once".into(),
        kind: ArtifactKind::Document,
        media_type: "text/markdown".into(),
        content: b"saved".to_vec(),
        provenance: ArtifactProvenance {
            execution_id: Some(attempt.id),
            agent_id: Some("atlas".into()),
            capability: CapabilityId::DocumentCreate,
        },
        input_artifacts: vec![],
    })
    .await
    .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    h.drain().await;
    assert_eq!(status(&h, &id), TaskStatus::Succeeded);
    assert_eq!(artifacts(&h, &h.project_id).len(), 1);
}
