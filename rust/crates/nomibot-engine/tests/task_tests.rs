use nomibot_core::*;
use nomibot_engine::{EngineConfig, NomiBotEngine};
use nomibot_llm::FakeLlmProvider;
use std::path::PathBuf;
use std::sync::Arc;

fn test_engine() -> Arc<NomiBotEngine> {
    let tmp = tempfile::tempdir().unwrap();
    let config = EngineConfig {
        host_id: "phase2-host".into(),
        host_name: "Nomi Phase 2".into(),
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

fn create_task(project_id: &str, title: &str, assignee: Option<TaskAssignee>) -> Command {
    Command::CreateTask {
        project_id: project_id.into(),
        title: title.into(),
        description: format!("Description for {title}"),
        priority: TaskPriority::Normal,
        assignee,
    }
}

async fn create_project(engine: &Arc<NomiBotEngine>, id: &str, name: &str) -> String {
    let organization = engine
        .dispatch_command(command(
            &format!("{id}-org"),
            Command::CreateOrganization {
                name: format!("{name} organization"),
            },
        ))
        .await
        .unwrap();
    let CommandResult::Created {
        id: organization_id,
    } = organization.result
    else {
        panic!("expected organization id");
    };
    create_project_in_organization(engine, id, &organization_id, name).await
}

async fn create_project_in_organization(
    engine: &Arc<NomiBotEngine>,
    id: &str,
    organization_id: &str,
    name: &str,
) -> String {
    let project = engine
        .dispatch_command(command(
            &format!("{id}-project"),
            Command::CreateProject {
                organization_id: organization_id.into(),
                department_id: None,
                name: name.into(),
                description: String::new(),
            },
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: project_id } = project.result else {
        panic!("expected project id");
    };
    project_id
}

#[tokio::test]
async fn task_lifecycle_is_idempotent_correlated_and_dependency_gated() {
    let engine = test_engine();
    let project_id = create_project(&engine, "main", "Build Nomi").await;
    engine
        .dispatch_command(command(
            "add-atlas",
            Command::AddProjectAgent {
                project_id: project_id.clone(),
                agent_id: "atlas".into(),
                role: "engineer".into(),
            },
        ))
        .await
        .unwrap();

    let create = Command::CreateTask {
        project_id: project_id.clone(),
        title: "Implement task state".into(),
        description: "Persist state before delegating execution.".into(),
        priority: TaskPriority::High,
        assignee: Some(TaskAssignee {
            participant_id: "atlas".into(),
            participant_kind: ParticipantKind::Agent,
        }),
    };
    let create_envelope = command("create-task-1", create.clone());
    let first = engine
        .dispatch_command(create_envelope.clone())
        .await
        .unwrap();
    let CommandResult::Created { id: task_id } = first.result else {
        panic!("expected task ID");
    };
    let seq_after_create = engine.storage.latest_seq().unwrap();
    let replay = engine.dispatch_command(create_envelope).await.unwrap();
    assert_eq!(
        replay.result,
        CommandResult::Created {
            id: task_id.clone()
        }
    );
    assert_eq!(replay.committed_seq, first.committed_seq);
    assert_eq!(engine.storage.latest_seq().unwrap(), seq_after_create);

    let reused_command_id = engine
        .dispatch_command(command(
            "create-task-1",
            create_task(&project_id, "Different payload", None),
        ))
        .await;
    assert!(matches!(reused_command_id, Err(CoreError::Conflict { .. })));
    assert_eq!(engine.storage.latest_seq().unwrap(), seq_after_create);

    let follow_up = engine
        .dispatch_command(command(
            "create-task-2",
            create_task(&project_id, "Review task state", None),
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: follow_up_id } = follow_up.result else {
        panic!("expected follow-up task ID");
    };
    engine
        .dispatch_command(command(
            "dependency-1",
            Command::AddTaskDependency {
                task_id: follow_up_id.clone(),
                depends_on_task_id: task_id.clone(),
            },
        ))
        .await
        .unwrap();

    let assign_follow_up = command(
        "assign-follow-up",
        Command::AssignTask {
            task_id: follow_up_id.clone(),
            assignee: Some(TaskAssignee {
                participant_id: "atlas".into(),
                participant_kind: ParticipantKind::Agent,
            }),
        },
    );
    let assigned = engine
        .dispatch_command(assign_follow_up.clone())
        .await
        .unwrap();
    let seq_after_assignment = engine.storage.latest_seq().unwrap();
    let repeated_assignment = engine.dispatch_command(assign_follow_up).await.unwrap();
    assert_eq!(repeated_assignment.committed_seq, assigned.committed_seq);
    assert_eq!(engine.storage.latest_seq().unwrap(), seq_after_assignment);

    let cycle = engine
        .dispatch_command(command(
            "dependency-cycle",
            Command::AddTaskDependency {
                task_id: task_id.clone(),
                depends_on_task_id: follow_up_id.clone(),
            },
        ))
        .await;
    assert!(matches!(cycle, Err(CoreError::Validation { .. })));

    let blocked_start = engine
        .dispatch_command(command(
            "start-follow-up-early",
            Command::SetTaskStatus {
                task_id: follow_up_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await;
    assert!(matches!(blocked_start, Err(CoreError::Conflict { .. })));

    engine
        .dispatch_command(command(
            "start-prerequisite",
            Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await
        .unwrap();
    let complete_prerequisite = command(
        "complete-prerequisite",
        Command::SetTaskStatus {
            task_id: task_id.clone(),
            status: TaskStatus::Succeeded,
        },
    );
    let completed = engine
        .dispatch_command(complete_prerequisite.clone())
        .await
        .unwrap();
    let seq_after_complete = engine.storage.latest_seq().unwrap();
    let repeated_complete = engine
        .dispatch_command(complete_prerequisite)
        .await
        .unwrap();
    assert_eq!(repeated_complete.committed_seq, completed.committed_seq);
    assert_eq!(engine.storage.latest_seq().unwrap(), seq_after_complete);

    let invalid_transition = engine
        .dispatch_command(command(
            "reopen-succeeded-task",
            Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await;
    assert!(matches!(
        invalid_transition,
        Err(CoreError::Conflict { .. })
    ));
    assert_eq!(engine.storage.latest_seq().unwrap(), seq_after_complete);

    engine
        .dispatch_command(command(
            "start-follow-up",
            Command::SetTaskStatus {
                task_id: follow_up_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await
        .unwrap();

    let snapshot = engine
        .query_snapshot(SnapshotQuery::TaskDetail {
            task_id: task_id.clone(),
        })
        .unwrap();
    let SnapshotData::TaskDetail(detail) = snapshot.data else {
        panic!("expected task detail");
    };
    assert_eq!(detail.task.status, TaskStatus::Succeeded);
    assert_eq!(detail.task.priority, TaskPriority::High);
    assert_eq!(
        detail.task.assignee.as_ref().unwrap().participant_id,
        "atlas"
    );
    assert_eq!(detail.task.correlation_id, task_id);

    let follow_up_detail = engine
        .query_snapshot(SnapshotQuery::TaskDetail {
            task_id: follow_up_id.clone(),
        })
        .unwrap();
    let SnapshotData::TaskDetail(follow_up_detail) = follow_up_detail.data else {
        panic!("expected task detail");
    };
    assert_eq!(follow_up_detail.dependencies.len(), 1);
    assert_eq!(follow_up_detail.dependencies[0].task_id, follow_up_id);
    assert_eq!(follow_up_detail.dependencies[0].depends_on_task_id, task_id);

    let task_events = engine
        .storage
        .events_after(0, 100)
        .unwrap()
        .into_iter()
        .filter(|event| {
            matches!(
                &event.event,
                DomainEvent::TaskCreated { .. }
                    | DomainEvent::TaskAssigned { .. }
                    | DomainEvent::TaskStatusChanged { .. }
                    | DomainEvent::TaskDependencyAdded { .. }
            )
        })
        .collect::<Vec<_>>();
    assert!(!task_events.is_empty());
    assert!(task_events.iter().all(|event| event.event_id.is_some()));
    assert!(task_events.iter().any(|event| {
        event.correlation_id.as_deref() == Some(detail.task.id.as_str())
            && event.causation_id.as_deref() == Some("create-task-1")
    }));
    let event_ids = task_events
        .iter()
        .filter_map(|event| event.event_id.as_deref())
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(event_ids.len(), task_events.len());

    let project_tasks = engine
        .query_snapshot(SnapshotQuery::ProjectTasks { project_id })
        .unwrap();
    let SnapshotData::ProjectTasks(project_tasks) = project_tasks.data else {
        panic!("expected project tasks");
    };
    assert_eq!(project_tasks.tasks.len(), 2);
}

#[tokio::test]
async fn task_assignment_dependencies_and_snapshots_are_project_scoped() {
    let engine = test_engine();
    let organization = engine
        .dispatch_command(command(
            "shared-org",
            Command::CreateOrganization {
                name: "Shared organization".into(),
            },
        ))
        .await
        .unwrap();
    let CommandResult::Created {
        id: organization_id,
    } = organization.result
    else {
        panic!("expected organization id");
    };
    let project_a =
        create_project_in_organization(&engine, "a", &organization_id, "Project A").await;
    let project_b =
        create_project_in_organization(&engine, "b", &organization_id, "Project B").await;
    engine
        .dispatch_command(command(
            "add-atlas-a",
            Command::AddProjectAgent {
                project_id: project_a.clone(),
                agent_id: "atlas".into(),
                role: "engineer".into(),
            },
        ))
        .await
        .unwrap();

    let task_a = engine
        .dispatch_command(command(
            "task-a",
            create_task(
                &project_a,
                "Project A task",
                Some(TaskAssignee {
                    participant_id: "atlas".into(),
                    participant_kind: ParticipantKind::Agent,
                }),
            ),
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: task_a_id } = task_a.result else {
        panic!("expected task ID");
    };
    let invalid_assignment = engine
        .dispatch_command(command(
            "task-b-invalid-assignee",
            create_task(
                &project_b,
                "Project B task",
                Some(TaskAssignee {
                    participant_id: "atlas".into(),
                    participant_kind: ParticipantKind::Agent,
                }),
            ),
        ))
        .await;
    assert!(invalid_assignment.is_err());

    let task_b = engine
        .dispatch_command(command(
            "task-b",
            create_task(&project_b, "Project B task", None),
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: task_b_id } = task_b.result else {
        panic!("expected task ID");
    };

    let cross_project_dependency = engine
        .dispatch_command(command(
            "cross-project-dependency",
            Command::AddTaskDependency {
                task_id: task_b_id,
                depends_on_task_id: task_a_id,
            },
        ))
        .await;
    assert!(cross_project_dependency.is_err());

    let tasks_a = engine
        .query_snapshot(SnapshotQuery::ProjectTasks {
            project_id: project_a.clone(),
        })
        .unwrap();
    let SnapshotData::ProjectTasks(tasks_a) = tasks_a.data else {
        panic!("expected project tasks");
    };
    assert_eq!(tasks_a.tasks.len(), 1);
    assert_eq!(tasks_a.tasks[0].project_id, project_a);

    let tasks_b = engine
        .query_snapshot(SnapshotQuery::ProjectTasks {
            project_id: project_b,
        })
        .unwrap();
    let SnapshotData::ProjectTasks(tasks_b) = tasks_b.data else {
        panic!("expected project tasks");
    };
    assert_eq!(tasks_b.tasks.len(), 1);
}

#[tokio::test]
async fn engine_execution_operations_publish_persisted_attempt_events() {
    let engine = test_engine();
    let project_id = create_project(&engine, "execution", "Execution project").await;
    let task = engine
        .dispatch_command(command(
            "execution-task",
            create_task(&project_id, "Run the build", None),
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: task_id } = task.result else {
        panic!("expected task ID");
    };
    engine
        .dispatch_command(command(
            "execution-task-start",
            Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await
        .unwrap();

    let mut events = engine.subscribe_events_rx();
    let attempt = engine
        .enqueue_execution_attempt("engine-attempt-create", &task_id)
        .unwrap();
    assert_eq!(attempt.status, ExecutionAttemptStatus::Queued);
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ExecutionAttemptQueued { .. }
    ));

    let claimed = engine
        .claim_next_execution("engine-claim", "worker-engine", 60_000)
        .unwrap()
        .unwrap();
    assert_eq!(claimed.status, ExecutionAttemptStatus::Running);
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ExecutionClaimed {
            reclaimed: false,
            ..
        }
    ));

    let checkpoint = serde_json::json!({"stage": "test"});
    let saved = engine
        .save_execution_checkpoint(
            "engine-checkpoint",
            &attempt.id,
            "worker-engine",
            claimed.lease_generation,
            0,
            &checkpoint,
        )
        .unwrap();
    assert_eq!(saved.checkpoint_revision, 1);
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ExecutionCheckpointSaved { .. }
    ));

    let finished = engine
        .finish_execution_attempt(
            "engine-finish",
            &attempt.id,
            "worker-engine",
            claimed.lease_generation,
            ExecutionAttemptStatus::Succeeded,
        )
        .unwrap();
    assert_eq!(finished.status, ExecutionAttemptStatus::Succeeded);
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ExecutionAttemptFinished {
            status: ExecutionAttemptStatus::Succeeded,
            ..
        }
    ));
}
