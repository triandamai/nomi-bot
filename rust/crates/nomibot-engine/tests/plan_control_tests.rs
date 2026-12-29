//! Seeing a plan before it starts, changing it, stopping it, and carrying on.

mod common;

use common::Harness;
use nomibot_core::*;
use nomibot_llm::FakeLlmProvider;
use std::sync::Arc;

fn detail(h: &Harness, plan_id: &str) -> PlanDetail {
    let query = SnapshotQuery::PlanDetail {
        task_id: plan_id.into(),
    };
    match h.engine.query_snapshot(query).unwrap().data {
        SnapshotData::PlanDetail(detail) => detail,
        _ => panic!("wrong snapshot"),
    }
}

fn titles(detail: &PlanDetail) -> Vec<&str> {
    detail.steps.iter().map(|s| s.task.title.as_str()).collect()
}

async fn project(h: &Harness, kind: ProjectKind) -> String {
    h.create(Command::StartProject {
        draft: ProjectDraft {
            organization_id: h.organization_id.clone(),
            department_id: None,
            name: kind.label().into(),
            description: String::new(),
            kind: Some(kind),
            folder: ProjectFolder::New { parent: None },
        },
    })
    .await
}

async fn propose(h: &Harness, project_id: &str, instruction: &str) -> String {
    h.create(Command::ProposeWork {
        project_id: project_id.into(),
        instruction: instruction.into(),
    })
    .await
}

fn owner(h: &Harness, step: &PlanStepView) -> String {
    let id = &step.task.assignee.as_ref().unwrap().participant_id;
    h.engine.storage.get_agent(id).unwrap().unwrap().name
}

async fn start(h: &Harness, plan_id: &str) {
    h.run(Command::StartTaskPlan {
        task_id: plan_id.into(),
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn code_work_is_built_and_tested_and_waits_to_be_started() {
    let provider = Arc::new(FakeLlmProvider::from_texts(["built", "tested", "checked"]));
    let h = Harness::with_provider(provider.clone()).await;
    let game = project(&h, ProjectKind::Game).await;
    let plan = propose(&h, &game, "Catch falling beans").await;
    assert_eq!(h.drain().await, 0);

    let proposed = detail(&h, &plan);
    assert_eq!(proposed.plan.status, TaskStatus::Pending);
    let owners: Vec<_> = proposed.steps.iter().map(|s| owner(&h, s)).collect();
    assert_eq!(owners, ["Engineer", "QA Engineer", "Reviewer"]);
    start(&h, &plan).await;
    h.drain().await;
    assert_eq!(detail(&h, &plan).plan.status, TaskStatus::Succeeded);
    assert!(format!("{:?}", provider.requests()[0]).contains("Catch falling beans"));

    // Naming someone still goes to just them.
    let asked = detail(&h, &propose(&h, &game, "@Reviewer read it again").await);
    assert_eq!(asked.steps.len(), 1);
    assert_eq!(owner(&h, &asked.steps[0]), "Reviewer");
}

#[tokio::test]
async fn the_first_request_in_a_creative_project_makes_its_kind_of_file() {
    let h = Harness::new(&["direction", "draft", "review", "# Final"]).await;
    let document = project(&h, ProjectKind::Document).await;
    let first = propose(&h, &document, "Palm sugar latte launch").await;
    assert!(detail(&h, &first)
        .steps
        .iter()
        .filter_map(|s| s.deliverable.as_ref())
        .any(|d| d.spec.kind == ArtifactKind::Document));
    start(&h, &first).await;
    h.drain().await;
    // Once there is a file, a short remark is not a whole new production.
    let next = detail(&h, &propose(&h, &document, "Who is it for?").await);
    assert_eq!(next.steps.len(), 1);
}

#[tokio::test]
async fn a_plan_can_change_until_it_starts() {
    let h = Harness::new(&["a", "b", "c"]).await;
    let game = project(&h, ProjectKind::Game).await;
    let plan = propose(&h, &game, "A game").await;
    let before = detail(&h, &plan);
    let testing = before.steps[1].task.title.clone();

    let draft = before
        .repeat_draft()
        .without_step("step-2")
        .with_step("Write a short how-to");
    let update = |plan_id: &str, draft: TaskPlanDraft| Command::UpdateTaskPlan {
        task_id: plan_id.into(),
        plan: draft,
    };
    h.run(update(&plan, draft.clone())).await.unwrap();
    let after = detail(&h, &plan);
    assert_eq!(after.plan.id, plan);
    assert_eq!(after.steps.len(), 3);
    assert!(!titles(&after).contains(&testing.as_str()));
    assert_eq!(after.steps[2].task.title, "Write a short how-to");
    // What waited for the removed step now waits for what came before it.
    assert_eq!(after.steps[1].depends_on, [after.steps[0].task.id.clone()]);
    assert_eq!(after.steps[2].depends_on, [after.steps[1].task.id.clone()]);

    let empty = TaskPlanDraft {
        steps: vec![],
        ..draft.clone()
    };
    assert!(h.run(update(&plan, empty)).await.is_err());
    assert_eq!(detail(&h, &plan).steps.len(), 3);

    start(&h, &plan).await;
    assert!(matches!(
        h.run(update(&plan, draft)).await,
        Err(CoreError::Conflict { .. })
    ));
    h.drain().await;
    assert_eq!(detail(&h, &plan).plan.status, TaskStatus::Succeeded);
}

#[tokio::test]
async fn a_failed_plan_carries_on_from_the_step_that_stopped() {
    // The second step has no answer left, so it fails.
    let provider = Arc::new(FakeLlmProvider::from_texts(["built"]));
    let h = Harness::with_provider(provider.clone()).await;
    let game = project(&h, ProjectKind::Game).await;
    let plan = propose(&h, &game, "A game").await;
    start(&h, &plan).await;
    h.drain().await;
    let failed = detail(&h, &plan);
    assert_eq!(failed.plan.status, TaskStatus::Failed);
    assert_eq!(failed.steps[0].task.status, TaskStatus::Succeeded);
    assert_eq!(failed.steps[1].task.status, TaskStatus::Failed);

    let resume = || Command::ResumeTaskPlan {
        task_id: plan.clone(),
    };
    h.run(resume()).await.unwrap();
    let resumed = detail(&h, &plan);
    assert_eq!(resumed.plan.status, TaskStatus::InProgress);
    assert_eq!(resumed.steps[0].task.status, TaskStatus::Succeeded);
    assert_eq!(resumed.steps[1].task.status, TaskStatus::InProgress);
    // Only one run at a time.
    assert!(h.run(resume()).await.is_err());
    h.drain().await;
    // The finished step is not done, or paid for, again.
    assert_eq!(detail(&h, &plan).steps[0].attempts.len(), 1);
    assert_eq!(detail(&h, &plan).steps[1].attempts.len(), 2);
}

#[tokio::test]
async fn stopped_work_can_carry_on_and_finish() {
    let h = Harness::new(&["built", "tested", "checked"]).await;
    let game = project(&h, ProjectKind::Game).await;
    let plan = propose(&h, &game, "A game").await;
    let resume = || Command::ResumeTaskPlan {
        task_id: plan.clone(),
    };
    assert!(h.run(resume()).await.is_err(), "it has not started");
    start(&h, &plan).await;
    h.run(Command::SetTaskStatus {
        task_id: plan.clone(),
        status: TaskStatus::Cancelled,
    })
    .await
    .unwrap();
    assert_eq!(h.drain().await, 0);
    h.run(resume()).await.unwrap();
    h.drain().await;
    let done = detail(&h, &plan);
    assert_eq!(done.plan.status, TaskStatus::Succeeded);
    assert!(h.run(resume()).await.is_err(), "it is finished");
}
