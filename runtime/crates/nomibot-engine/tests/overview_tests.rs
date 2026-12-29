mod common;

use common::Harness;
use nomibot_core::*;

fn overview(h: &Harness) -> OrganizationOverview {
    match h
        .engine
        .query_snapshot(SnapshotQuery::OrganizationOverview {
            organization_id: h.organization_id.clone(),
        })
        .unwrap()
        .data
    {
        SnapshotData::OrganizationOverview(overview) => overview,
        _ => panic!("wrong snapshot"),
    }
}

fn plan_detail(h: &Harness, plan_id: &str) -> PlanDetail {
    match h
        .engine
        .query_snapshot(SnapshotQuery::PlanDetail {
            task_id: plan_id.into(),
        })
        .unwrap()
        .data
    {
        SnapshotData::PlanDetail(detail) => detail,
        _ => panic!("wrong snapshot"),
    }
}

async fn assign(h: &Harness, instruction: &str) -> Result<CommandResult, CoreError> {
    h.run(Command::AssignWork {
        project_id: h.project_id.clone(),
        instruction: instruction.into(),
    })
    .await
}

async fn assigned_plan(h: &Harness, instruction: &str) -> PlanDetail {
    let CommandResult::Created { id } = assign(h, instruction).await.unwrap() else {
        panic!()
    };
    plan_detail(h, &id)
}

#[tokio::test]
async fn the_overview_follows_work_from_start_to_review() {
    let h = Harness::new(&["direction", "# Draft", "review", "# Final"]).await;
    h.run(Command::InstallStudioCrew {
        project_id: h.project_id.clone(),
    })
    .await
    .unwrap();
    let plan_id = h
        .create(Command::StartStudioProduction {
            project_id: h.project_id.clone(),
            kind: ArtifactKind::Document,
            title: "Launch post".into(),
            brief: "Announce it.".into(),
        })
        .await;
    let before = overview(&h);
    assert_eq!(before.projects.len(), 1);
    let progress = &before.projects[0];
    assert_eq!((progress.finished_steps, progress.total_steps), (0, 4));
    assert_eq!(progress.running_steps, 1);
    let busy: Vec<_> = before
        .crew
        .iter()
        .filter_map(|c| c.current_task.as_deref())
        .collect();
    assert_eq!(busy, ["Set the direction"]);

    h.drain().await;
    let after = overview(&h);
    assert_eq!(after.projects[0].finished_steps, 4);
    assert!(after.crew.iter().all(|c| c.current_task.is_none()));
    assert_eq!(after.artifacts[0].title, "Launch post");
    assert_eq!(after.decisions.len(), 1);
    assert_eq!(after.decisions[0].title, "Launch post");
    let DecisionKind::Artifact { approval_id, .. } = &after.decisions[0].kind else {
        panic!("wrong decision")
    };
    assert_eq!(after.activity[0].project_id, h.project_id);
    assert!(after
        .activity
        .iter()
        .any(|item| item.text.contains("Finish the work")));

    h.run(Command::ResolveArtifactApproval {
        approval_id: approval_id.clone(),
        reviewer_id: h.owner_id.clone(),
        reviewer_kind: ParticipantKind::OrganizationMember,
        decision: ArtifactApprovalDecision::Approve,
        note: None,
    })
    .await
    .unwrap();
    assert!(overview(&h).decisions.is_empty());

    let detail = plan_detail(&h, &plan_id);
    assert_eq!(detail.steps.len(), 4);
    let last = detail
        .steps
        .iter()
        .find(|s| s.task.title == "Finish the work")
        .unwrap();
    assert_eq!(last.attempts.len(), 1);
    assert_eq!(last.result.as_deref(), Some("# Final"));
    assert_eq!(last.deliverable.as_ref().unwrap().version, Some(2));
    assert_eq!(last.depends_on.len(), 3);
}

#[tokio::test]
async fn failed_steps_explain_themselves() {
    let h = Harness::new(&[]).await;
    let detail = assigned_plan(&h, "Check the numbers").await;
    h.drain().await;
    let detail = plan_detail(&h, &detail.plan.id);
    assert_eq!(detail.plan.status, TaskStatus::Failed);
    assert!(detail.steps[0].problem.is_some());
}

#[tokio::test]
async fn plain_language_picks_the_right_people() {
    let h = Harness::new(&[]).await;
    // Without the Studio crew, work goes to one agent.
    let general = assigned_plan(&h, "Write a presentation about invoices").await;
    assert_eq!(general.steps.len(), 1);

    h.run(Command::InstallStudioCrew {
        project_id: h.project_id.clone(),
    })
    .await
    .unwrap();
    let deck = assigned_plan(&h, "Make a slide deck about invoices").await;
    assert!(deck.steps.len() > 1);
    let kinds: Vec<_> = deck
        .steps
        .iter()
        .filter_map(|s| s.deliverable.as_ref())
        .map(|d| d.spec.kind)
        .collect();
    assert!(kinds.iter().all(|k| *k == ArtifactKind::Presentation) && !kinds.is_empty());

    let named = assigned_plan(&h, "@Scout find three competitors for this deck").await;
    assert_eq!(named.steps.len(), 1);
    assert_eq!(
        named.steps[0]
            .task
            .assignee
            .as_ref()
            .unwrap()
            .participant_id,
        "scout"
    );

    // "imagery" and "videotape" are not requests for an image or a video.
    let plain = assigned_plan(&h, "Summarize the imagery and videotape rules").await;
    assert_eq!(plain.steps.len(), 1);
}

#[tokio::test]
async fn work_needs_an_instruction_and_someone_to_do_it() {
    let h = Harness::new(&[]).await;
    assert!(assign(&h, "   ").await.is_err());
    let empty = h.create_project("Empty").await;
    let result = h
        .run(Command::AssignWork {
            project_id: empty,
            instruction: "Do it".into(),
        })
        .await;
    assert!(matches!(result, Err(CoreError::Validation { .. })));
}

#[tokio::test]
async fn a_finished_plan_can_be_repeated_with_the_same_shape() {
    let h = Harness::new(&["direction", "# Draft", "review", "# Final"]).await;
    h.run(Command::InstallStudioCrew {
        project_id: h.project_id.clone(),
    })
    .await
    .unwrap();
    let detail = assigned_plan(&h, "Write a launch article").await;
    h.drain().await;
    let draft = plan_detail(&h, &detail.plan.id).repeat_draft();
    draft.validate().unwrap();

    let CommandResult::Created { id } = h
        .run(Command::CreateTaskPlan {
            project_id: h.project_id.clone(),
            plan: draft,
            start: false,
        })
        .await
        .unwrap()
    else {
        panic!()
    };
    let copy = plan_detail(&h, &id);
    let titles: Vec<_> = copy.steps.iter().map(|s| s.task.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Set the direction",
            "Write the draft",
            "Review the draft",
            "Finish the work"
        ]
    );
    let shape = |detail: &PlanDetail| -> Vec<_> {
        detail
            .steps
            .iter()
            .map(|s| {
                (
                    s.task.title.clone(),
                    s.task.assignee.clone(),
                    s.depends_on.len(),
                    s.deliverable.as_ref().map(|d| d.revises_task_id.is_some()),
                )
            })
            .collect()
    };
    assert_eq!(shape(&copy), shape(&detail));
    // A repeat makes its own file.
    assert!(copy.steps.iter().all(|s| s
        .deliverable
        .as_ref()
        .is_none_or(|d| d.artifact_id.is_none())));
}
