//! One request makes a project of the right type and starts its crew.

mod common;

use common::Harness;
use nomibot_core::*;
use nomibot_engine::ProjectRequest;
use nomibot_llm::FakeLlmProvider;
use std::path::Path;
use std::sync::Arc;

fn ask(h: &Harness, request: &str) -> ProjectRequest {
    ProjectRequest {
        organization_id: h.organization_id.clone(),
        name: String::new(),
        request: request.into(),
        kind: None,
        folder: ProjectFolder::New { parent: None },
    }
}

fn project(h: &Harness, id: &str) -> Project {
    h.engine.storage.get_project(id).unwrap().unwrap()
}

/// Requests, oldest first.
fn plans(h: &Harness, id: &str) -> Vec<Task> {
    let mut plans = h.tasks(id);
    plans.retain(|task| task.parent_task_id.is_none());
    plans.sort_by_key(|task| task.created_at_ms);
    plans
}

fn files(h: &Harness) -> Vec<Artifact> {
    let query = SnapshotQuery::OrganizationOverview {
        organization_id: h.organization_id.clone(),
    };
    match h.engine.query_snapshot(query).unwrap().data {
        SnapshotData::OrganizationOverview(overview) => overview.artifacts,
        _ => panic!("wrong snapshot"),
    }
}

async fn say(h: &Harness, id: &str, instruction: &str) -> Task {
    let plan = h
        .create(Command::AssignWork {
            project_id: id.into(),
            instruction: instruction.into(),
        })
        .await;
    h.engine.storage.get_task(&plan).unwrap().unwrap()
}

#[tokio::test]
async fn one_request_makes_the_project_and_starts_the_crew() {
    let h = Harness::new(&["Built.", "Tested.", "Good."]).await;
    let request = "Build a small game where a cup catches falling beans";
    let started = h.engine.begin_project(ask(&h, request)).await.unwrap();
    assert!(started.problem.is_none());

    let made = project(&h, &started.project_id);
    assert_eq!(made.kind, Some(ProjectKind::Game));
    assert_eq!(made.name, "Small game");
    let plan = plans(&h, &made.id)[0].clone();
    assert_eq!(plan.description, request);
    assert_eq!(plan.status, TaskStatus::InProgress);
    assert_eq!(h.drain().await, 3);
    assert_eq!(plans(&h, &made.id)[0].status, TaskStatus::Succeeded);
}

#[tokio::test]
async fn scout_decides_the_type_only_when_the_words_do_not() {
    let provider = Arc::new(FakeLlmProvider::from_texts(["presentation"]));
    let h = Harness::with_provider(provider.clone()).await;
    let clear = h.engine.begin_project(ask(&h, "A website for my cafe"));
    let clear = clear.await.unwrap().project_id;
    assert_eq!(project(&h, &clear).kind, Some(ProjectKind::Website));
    assert!(provider.requests().is_empty());

    let unclear = h.engine.begin_project(ask(&h, "Help me convince investors"));
    let unclear = unclear.await.unwrap().project_id;
    assert_eq!(project(&h, &unclear).kind, Some(ProjectKind::Presentation));
    assert_eq!(provider.requests().len(), 1);

    // Nobody answers now, and the work still starts.
    let silent = h.engine.begin_project(ask(&h, "Help me convince my landlord"));
    let silent = silent.await.unwrap().project_id;
    assert_eq!(project(&h, &silent).kind, Some(ProjectKind::Document));
}

#[tokio::test]
async fn a_choice_a_person_made_is_kept() {
    let h = Harness::new(&[]).await;
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("warung");
    std::fs::create_dir(&place).unwrap();
    let request = ProjectRequest {
        kind: Some(ProjectKind::Document),
        folder: ProjectFolder::Existing {
            path: place.to_string_lossy().into_owned(),
        },
        ..ask(&h, "Write down how this website works")
    };
    let id = h.engine.begin_project(request).await.unwrap().project_id;
    let made = project(&h, &id);
    assert_eq!(made.kind, Some(ProjectKind::Document));
    // A folder already has a name people know.
    assert_eq!(made.name, "warung");
    let named = ProjectRequest {
        name: " Kopi ".into(),
        ..ask(&h, "A website")
    };
    let id = h.engine.begin_project(named).await.unwrap().project_id;
    assert_eq!(project(&h, &id).name, "Kopi");
}

#[tokio::test]
async fn the_same_request_twice_makes_two_projects() {
    let h = Harness::new(&[]).await;
    let first = h.engine.begin_project(ask(&h, "A todo app")).await.unwrap();
    let second = h.engine.begin_project(ask(&h, "A todo app")).await.unwrap();
    assert_eq!(project(&h, &first.project_id).name, "Todo app");
    assert_eq!(project(&h, &second.project_id).name, "Todo app 2");
}

#[tokio::test]
async fn work_that_cannot_start_says_why_and_keeps_the_project() {
    let h = Harness::new(&[]).await;
    let started = h.engine.begin_project(ask(&h, "A video about coffee"));
    let started = started.await.unwrap();
    let problem = started.problem.unwrap();
    assert!(problem.user_message().contains("API key"), "{problem:?}");
    assert!(plans(&h, &started.project_id).is_empty());

    let empty = h.engine.begin_project(ask(&h, "  ")).await;
    assert!(matches!(empty, Err(CoreError::Validation { .. })));
}

#[tokio::test]
async fn a_chosen_type_wins_over_other_words_in_the_request() {
    let h = Harness::new(&["direction", "# One", "review", "# Two"]).await;
    let started = h
        .engine
        .begin_project(ask(&h, "A presentation about our video channel"))
        .await
        .unwrap();
    assert!(started.problem.is_none(), "{:?}", started.problem);
    h.drain().await;
    assert_eq!(files(&h)[0].kind, ArtifactKind::Presentation);
}

#[tokio::test]
async fn a_follow_up_changes_the_file_instead_of_making_another() {
    let h = Harness::new(&["direction", "# One", "review", "# Two", "# Blue"]).await;
    let started = h.engine.begin_project(ask(&h, "Slides about coffee"));
    let id = started.await.unwrap().project_id;
    h.drain().await;
    let before = files(&h);
    assert_eq!(before.len(), 1);

    let plan = say(&h, &id, "Make it blue").await;
    assert_eq!(plan.description, "Make it blue");
    assert_eq!(h.drain().await, 1);
    let after = files(&h);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, before[0].id);
    assert_eq!(after[0].current_version, before[0].current_version + 1);

    // Another kind of file is new work.
    let plan = say(&h, &id, "Write a report too").await;
    assert_eq!(h.engine.storage.list_task_children(&plan.id).unwrap().len(), 4);
}

#[tokio::test]
async fn requests_in_one_folder_take_turns() {
    let h = Harness::new(&["a"; 8]).await;
    let id = h.engine.begin_project(ask(&h, "A todo app")).await.unwrap();
    let id = id.project_id;
    say(&h, &id, "Add sounds").await;
    let other = h.engine.begin_project(ask(&h, "A cafe website")).await;
    let other = other.unwrap().project_id;

    let storage = &h.engine.storage;
    let claim = |worker: &str| {
        let claimed = storage.claim_next_execution(worker, worker, 9_000_000_000_000, 60_000);
        let attempt = claimed.unwrap().value?;
        storage.get_task(&attempt.task_id).unwrap()
    };
    let first = claim("one").unwrap();
    assert_eq!(first.parent_task_id, Some(plans(&h, &id)[0].id.clone()));
    // The second request waits, but another project does not.
    assert_eq!(claim("two").unwrap().project_id, other);
    assert!(claim("three").is_none());

    // Stopping the first lets the second begin.
    h.run(Command::SetTaskStatus {
        task_id: plans(&h, &id)[0].id.clone(),
        status: TaskStatus::Cancelled,
    })
    .await
    .unwrap();
    let next = claim("four").unwrap();
    assert_eq!(next.parent_task_id, Some(plans(&h, &id)[1].id.clone()));
    assert!(Path::new(&project(&h, &id).folder.unwrap()).is_dir());
}

async fn ask_one(h: &Harness, id: &str, agent_id: &str, text: &str) -> Result<Task, CoreError> {
    let asked = h
        .run(Command::AskCrewMember {
            project_id: id.into(),
            agent_id: agent_id.into(),
            instruction: text.into(),
        })
        .await?;
    let CommandResult::Created { id } = asked else {
        panic!("expected a plan, got {asked:?}");
    };
    Ok(h.engine.storage.get_task(&id)?.unwrap())
}

#[tokio::test]
async fn one_crew_member_can_be_asked_and_knows_what_was_just_done() {
    let replies = ["The cup moves with the mouse.", "All tests pass.", "Looks good.", "Because a mouse is precise."];
    let provider = Arc::new(FakeLlmProvider::from_texts(replies));
    let h = Harness::with_provider(provider.clone()).await;
    let begun = h.engine.begin_project(ask(&h, "Build a small game with a cup"));
    let id = begun.await.unwrap().project_id;
    assert_eq!(h.drain().await, 3);

    let crew = h.engine.storage.list_project_participants(&id).unwrap();
    let engineer = crew.iter().find(|p| p.role == "engineer").unwrap();
    // The named person in the text does not change who was chosen.
    let question = "Why the mouse? @Reviewer said keys.";
    let plan = ask_one(&h, &id, &engineer.participant_id, question).await.unwrap();
    assert_eq!(plan.description, question);
    assert_eq!(plan.status, TaskStatus::InProgress);
    let steps = h.engine.storage.list_task_children(&plan.id).unwrap();
    assert_eq!(steps.len(), 1);
    let assignee = steps[0].assignee.as_ref().unwrap();
    assert_eq!(assignee.participant_id, engineer.participant_id);

    assert_eq!(h.drain().await, 1);
    let sent = format!("{:?}", provider.requests().last().unwrap());
    for earlier in &replies[..3] {
        assert!(sent.contains(earlier), "{earlier} is missing");
    }
}

#[tokio::test]
async fn only_the_crew_of_a_project_can_be_asked_in_it() {
    let h = Harness::new(&[]).await;
    let begun = h.engine.begin_project(ask(&h, "Build a small game"));
    let id = begun.await.unwrap().project_id;
    let before = plans(&h, &id).len();
    // Scout exists, but never joined this project. A person is not an agent.
    for stranger in ["scout", "nobody", h.owner_id.as_str()] {
        let refused = ask_one(&h, &id, stranger, "Read the files").await;
        assert!(matches!(refused, Err(CoreError::Validation { .. })), "{stranger}: {refused:?}");
    }
    assert!(ask_one(&h, &id, "scout", "  ").await.is_err());
    assert_eq!(plans(&h, &id).len(), before);
}
