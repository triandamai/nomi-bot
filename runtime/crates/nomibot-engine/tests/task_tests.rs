use nomibot_agent::{AgentRuntime, TurnInput, TurnOutcome};
use nomibot_core::*;
use nomibot_engine::{EngineConfig, NomiBotEngine};
use nomibot_llm::FakeLlmProvider;
use nomibot_plugins::InMemorySecretStore;
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::Notify;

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

fn persistent_test_engine(data_dir: PathBuf) -> Arc<NomiBotEngine> {
    NomiBotEngine::open(
        EngineConfig {
            host_id: "phase2-persistent-host".into(),
            host_name: "Nomi Phase 2 Persistent".into(),
            data_dir,
            listen_addr: "127.0.0.1:0".into(),
        },
        InMemorySecretStore::new(),
    )
    .unwrap()
}

struct FakeRuntimeGate {
    started: Notify,
    release: Notify,
}

struct FakeAttemptRuntime {
    calls: Arc<AtomicUsize>,
    response: TurnOutcome,
    gate: Option<Arc<FakeRuntimeGate>>,
}

struct FakeFailingRuntime {
    error: CoreError,
}

#[async_trait::async_trait]
impl AgentRuntime for FakeFailingRuntime {
    async fn run_turn(&self, _input: TurnInput) -> Result<TurnOutcome, CoreError> {
        Err(self.error.clone())
    }
}

struct FakeApprovalRuntime {
    storage: nomibot_storage::Storage,
    request_id: String,
    arguments: serde_json::Value,
}

#[async_trait::async_trait]
impl AgentRuntime for FakeApprovalRuntime {
    async fn run_turn(&self, input: TurnInput) -> Result<TurnOutcome, CoreError> {
        let execution = input.execution_context.ok_or_else(|| {
            CoreError::validation(Some("execution_context"), "missing task context")
        })?;
        self.storage.insert_approval(
            &self.request_id,
            &input.agent.id,
            &input.conversation_id,
            &input.thread_id,
            "write_file",
            "Write a generated file.",
            Some("./output.txt"),
            Some(&execution.task_id),
            Some(&execution.attempt_id),
            Some(&self.arguments),
        )?;
        Ok(TurnOutcome::AwaitingApproval {
            request_id: self.request_id.clone(),
            tool_name: "write_file".into(),
            summary: "Approve writing the generated file.".into(),
            target_path: Some("./output.txt".into()),
            blocks: Vec::new(),
        })
    }
}

#[async_trait::async_trait]
impl AgentRuntime for FakeAttemptRuntime {
    async fn run_turn(&self, input: TurnInput) -> Result<TurnOutcome, CoreError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(gate) = &self.gate {
            gate.started.notify_one();
            gate.release.notified().await;
        }
        if input.cancel_flag.load(Ordering::Relaxed) {
            Ok(TurnOutcome::Cancelled)
        } else {
            Ok(self.response.clone())
        }
    }
}

fn fake_turn_input(engine: &NomiBotEngine, cancel_flag: Arc<AtomicBool>) -> TurnInput {
    TurnInput {
        agent: engine.storage.get_agent("atlas").unwrap().unwrap(),
        conversation_id: "task-runtime-test".into(),
        thread_id: "task-runtime-test".into(),
        user_text: "Run the assigned task.".into(),
        skill_tags: Vec::new(),
        context_refs: Vec::new(),
        execution_context: None,
        cancel_flag,
    }
}

fn test_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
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

async fn create_active_task(engine: &Arc<NomiBotEngine>, id: &str) -> String {
    let project_id = create_project(engine, id, "Execution project").await;
    let task = engine
        .dispatch_command(command(
            &format!("{id}-task"),
            create_task(&project_id, "Run an execution attempt", None),
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: task_id } = task.result else {
        panic!("expected task id");
    };
    engine
        .dispatch_command(command(
            &format!("{id}-task-start"),
            Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await
        .unwrap();
    task_id
}

async fn create_assigned_active_task(engine: &Arc<NomiBotEngine>, id: &str) -> (String, String) {
    let project_id = create_project(engine, id, "Assigned execution project").await;
    engine
        .dispatch_command(command(
            &format!("{id}-add-agent"),
            Command::AddProjectAgent {
                project_id: project_id.clone(),
                agent_id: "atlas".into(),
                role: "engineer".into(),
            },
        ))
        .await
        .unwrap();
    let created = engine
        .dispatch_command(command(
            &format!("{id}-create-task"),
            create_task(
                &project_id,
                "Run an assigned task",
                Some(TaskAssignee {
                    participant_id: "atlas".into(),
                    participant_kind: ParticipantKind::Agent,
                }),
            ),
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: task_id } = created.result else {
        panic!("expected task id");
    };
    engine
        .dispatch_command(command(
            &format!("{id}-start-task"),
            Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await
        .unwrap();
    (project_id, task_id)
}

async fn create_subtask(
    engine: &Arc<NomiBotEngine>,
    command_id: &str,
    parent_task_id: &str,
    title: &str,
    assignee: Option<TaskAssignee>,
) -> String {
    let result = engine
        .dispatch_command(command(
            command_id,
            Command::CreateSubtask {
                parent_task_id: parent_task_id.into(),
                title: title.into(),
                description: String::new(),
                priority: TaskPriority::Normal,
                assignee,
            },
        ))
        .await
        .unwrap();
    let CommandResult::Created { id } = result.result else {
        panic!("expected child task id");
    };
    id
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
async fn supervisor_tasks_persist_hierarchy_and_wait_for_child_completion() {
    let engine = test_engine();
    let project_id = create_project(&engine, "hierarchy", "Delegation").await;
    let parent = engine
        .dispatch_command(command(
            "hierarchy-parent",
            create_task(&project_id, "Coordinate release", None),
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: parent_id } = parent.result else {
        panic!("expected parent task id");
    };
    engine
        .dispatch_command(command(
            "hierarchy-parent-start",
            Command::SetTaskStatus {
                task_id: parent_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await
        .unwrap();

    let create_child = command(
        "hierarchy-child",
        Command::CreateSubtask {
            parent_task_id: parent_id.clone(),
            title: "Run release checks".into(),
            description: "Verify the release candidate.".into(),
            priority: TaskPriority::High,
            assignee: None,
        },
    );
    let child = engine.dispatch_command(create_child.clone()).await.unwrap();
    let replay = engine.dispatch_command(create_child).await.unwrap();
    assert_eq!(child.result, replay.result);
    let CommandResult::Created { id: child_id } = child.result else {
        panic!("expected child task id");
    };
    let sibling = engine
        .dispatch_command(command(
            "hierarchy-sibling",
            Command::CreateSubtask {
                parent_task_id: parent_id.clone(),
                title: "Review the release plan".into(),
                description: "Review the candidate in parallel.".into(),
                priority: TaskPriority::Normal,
                assignee: None,
            },
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: sibling_id } = sibling.result else {
        panic!("expected sibling task id");
    };
    let child_detail = engine
        .query_snapshot(SnapshotQuery::TaskDetail {
            task_id: child_id.clone(),
        })
        .unwrap();
    let SnapshotData::TaskDetail(child_detail) = child_detail.data else {
        panic!("expected child task detail");
    };
    assert_eq!(
        child_detail.task.parent_task_id.as_deref(),
        Some(parent_id.as_str())
    );
    assert!(engine
        .dispatch_command(command(
            "hierarchy-child-depends-on-parent",
            Command::AddTaskDependency {
                task_id: child_id.clone(),
                depends_on_task_id: parent_id.clone(),
            },
        ))
        .await
        .is_err());

    let pending_parent = engine
        .dispatch_command(command(
            "hierarchy-pending-parent",
            create_task(&project_id, "Pending coordinator", None),
        ))
        .await
        .unwrap();
    let CommandResult::Created {
        id: pending_parent_id,
    } = pending_parent.result
    else {
        panic!("expected pending parent task id");
    };
    assert!(engine
        .dispatch_command(command(
            "hierarchy-child-on-pending-parent",
            Command::CreateSubtask {
                parent_task_id: pending_parent_id,
                title: "Invalid child".into(),
                description: String::new(),
                priority: TaskPriority::Normal,
                assignee: None,
            },
        ))
        .await
        .is_err());

    let parent_detail = engine
        .query_snapshot(SnapshotQuery::TaskDetail {
            task_id: parent_id.clone(),
        })
        .unwrap();
    let SnapshotData::TaskDetail(parent_detail) = parent_detail.data else {
        panic!("expected parent task detail");
    };
    assert_eq!(parent_detail.children.len(), 2);
    assert!(parent_detail
        .children
        .iter()
        .any(|child| child.id == child_id));
    assert!(parent_detail
        .children
        .iter()
        .any(|child| child.id == sibling_id));

    assert!(engine
        .dispatch_command(command(
            "hierarchy-parent-too-early",
            Command::SetTaskStatus {
                task_id: parent_id.clone(),
                status: TaskStatus::Succeeded,
            },
        ))
        .await
        .is_err());

    engine
        .dispatch_command(command(
            "hierarchy-child-start",
            Command::SetTaskStatus {
                task_id: child_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await
        .unwrap();
    engine
        .dispatch_command(command(
            "hierarchy-sibling-start",
            Command::SetTaskStatus {
                task_id: sibling_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await
        .unwrap();
    let child_attempt = engine
        .enqueue_execution_attempt("hierarchy-child-attempt", &child_id)
        .unwrap();
    let sibling_attempt = engine
        .enqueue_execution_attempt("hierarchy-sibling-attempt", &sibling_id)
        .unwrap();
    let first_claim = engine
        .claim_next_execution("hierarchy-worker-a-claim", "worker-a", 60_000)
        .unwrap()
        .unwrap();
    let second_claim = engine
        .claim_next_execution("hierarchy-worker-b-claim", "worker-b", 60_000)
        .unwrap()
        .unwrap();
    assert_ne!(first_claim.task_id, second_claim.task_id);
    assert!([child_id.as_str(), sibling_id.as_str()].contains(&first_claim.task_id.as_str()));
    assert!([child_id.as_str(), sibling_id.as_str()].contains(&second_claim.task_id.as_str()));
    let (child_claim, sibling_claim) = if first_claim.task_id == child_id {
        (first_claim, second_claim)
    } else {
        (second_claim, first_claim)
    };
    engine
        .finish_execution_attempt(
            "hierarchy-child-finish-attempt",
            &child_attempt.id,
            child_claim.lease_owner.as_deref().unwrap(),
            child_claim.lease_generation,
            ExecutionAttemptStatus::Succeeded,
        )
        .unwrap();
    engine
        .finish_execution_attempt(
            "hierarchy-sibling-finish-attempt",
            &sibling_attempt.id,
            sibling_claim.lease_owner.as_deref().unwrap(),
            sibling_claim.lease_generation,
            ExecutionAttemptStatus::Succeeded,
        )
        .unwrap();
    engine
        .dispatch_command(command(
            "hierarchy-child-finish",
            Command::SetTaskStatus {
                task_id: child_id,
                status: TaskStatus::Succeeded,
            },
        ))
        .await
        .unwrap();
    engine
        .dispatch_command(command(
            "hierarchy-sibling-finish",
            Command::SetTaskStatus {
                task_id: sibling_id,
                status: TaskStatus::Succeeded,
            },
        ))
        .await
        .unwrap();
    engine
        .dispatch_command(command(
            "hierarchy-parent-finish",
            Command::SetTaskStatus {
                task_id: parent_id,
                status: TaskStatus::Succeeded,
            },
        ))
        .await
        .unwrap();
}

#[tokio::test]
async fn supervisor_dispatch_queues_ready_subtasks_and_respects_dependency_order() {
    let engine = test_engine();
    let project_id = create_project(&engine, "dispatch", "Delegation dispatch").await;
    engine
        .dispatch_command(command(
            "dispatch-add-atlas",
            Command::AddProjectAgent {
                project_id: project_id.clone(),
                agent_id: "atlas".into(),
                role: "engineer".into(),
            },
        ))
        .await
        .unwrap();
    let agent = TaskAssignee {
        participant_id: "atlas".into(),
        participant_kind: ParticipantKind::Agent,
    };
    let parent = engine
        .dispatch_command(command(
            "dispatch-parent",
            create_task(&project_id, "Release supervisor", None),
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: parent_id } = parent.result else {
        panic!("expected parent task id");
    };
    engine
        .dispatch_command(command(
            "dispatch-parent-start",
            Command::SetTaskStatus {
                task_id: parent_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await
        .unwrap();

    let compile_id = create_subtask(
        &engine,
        "dispatch-compile",
        &parent_id,
        "Compile",
        Some(agent.clone()),
    )
    .await;
    let verify_id = create_subtask(
        &engine,
        "dispatch-verify",
        &parent_id,
        "Verify",
        Some(agent.clone()),
    )
    .await;
    let package_id = create_subtask(
        &engine,
        "dispatch-package",
        &parent_id,
        "Package",
        Some(agent),
    )
    .await;
    engine
        .dispatch_command(command(
            "dispatch-verify-after-compile",
            Command::AddTaskDependency {
                task_id: verify_id.clone(),
                depends_on_task_id: compile_id.clone(),
            },
        ))
        .await
        .unwrap();

    let dispatch = command(
        "dispatch-ready-first",
        Command::DispatchReadySubtasks {
            parent_task_id: parent_id.clone(),
        },
    );
    let mut events = engine.subscribe_events_rx();
    let first_dispatch = engine.dispatch_command(dispatch.clone()).await.unwrap();
    let replay = engine.dispatch_command(dispatch).await.unwrap();
    assert_eq!(first_dispatch.result, CommandResult::Ack);
    assert_eq!(replay.result, first_dispatch.result);

    let dispatched_events = std::iter::from_fn(|| events.try_recv().ok())
        .filter(|event| matches!(event.event, DomainEvent::ExecutionAttemptQueued { .. }))
        .count();
    assert_eq!(
        dispatched_events, 2,
        "only independent ready tasks are queued once"
    );

    let first_claim = engine
        .claim_next_execution("dispatch-claim-a", "dispatch-worker-a", 60_000)
        .unwrap()
        .unwrap();
    let second_claim = engine
        .claim_next_execution("dispatch-claim-b", "dispatch-worker-b", 60_000)
        .unwrap()
        .unwrap();
    assert_ne!(first_claim.task_id, second_claim.task_id);
    assert!([compile_id.as_str(), package_id.as_str()].contains(&first_claim.task_id.as_str()));
    assert!([compile_id.as_str(), package_id.as_str()].contains(&second_claim.task_id.as_str()));

    for (attempt, worker, operation) in [
        (
            first_claim.clone(),
            "dispatch-worker-a",
            "dispatch-finish-a",
        ),
        (
            second_claim.clone(),
            "dispatch-worker-b",
            "dispatch-finish-b",
        ),
    ] {
        engine
            .finish_execution_attempt(
                operation,
                &attempt.id,
                worker,
                attempt.lease_generation,
                ExecutionAttemptStatus::Succeeded,
            )
            .unwrap();
        engine
            .dispatch_command(command(
                &format!("dispatch-task-finish-{}", attempt.task_id),
                Command::SetTaskStatus {
                    task_id: attempt.task_id,
                    status: TaskStatus::Succeeded,
                },
            ))
            .await
            .unwrap();
    }

    // Completing the prerequisite automatically queues its sequential successor.
    let verify_claim = engine
        .claim_next_execution("dispatch-claim-verify", "dispatch-worker-c", 60_000)
        .unwrap()
        .unwrap();
    assert_eq!(verify_claim.task_id, verify_id);
    engine
        .finish_execution_attempt(
            "dispatch-finish-verify",
            &verify_claim.id,
            "dispatch-worker-c",
            verify_claim.lease_generation,
            ExecutionAttemptStatus::Succeeded,
        )
        .unwrap();
    engine
        .dispatch_command(command(
            "dispatch-task-finish-verify",
            Command::SetTaskStatus {
                task_id: verify_id,
                status: TaskStatus::Succeeded,
            },
        ))
        .await
        .unwrap();
    engine
        .dispatch_command(command(
            "dispatch-parent-finish",
            Command::SetTaskStatus {
                task_id: parent_id,
                status: TaskStatus::Succeeded,
            },
        ))
        .await
        .unwrap();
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
async fn fake_runtime_reclaim_fences_the_crashed_workers_completion() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().to_path_buf();
    let engine = persistent_test_engine(data_dir.clone());
    let task_id = create_active_task(&engine, "runtime-reclaim").await;
    let now = test_now_ms();
    let queued = engine
        .storage
        .enqueue_execution_attempt("runtime-reclaim-enqueue", &task_id, now)
        .unwrap()
        .value;
    let first_claim = engine
        .storage
        .claim_next_execution("runtime-reclaim-claim-a", "worker-a", now + 1, 10)
        .unwrap()
        .value
        .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let runtime = FakeAttemptRuntime {
        calls: calls.clone(),
        response: TurnOutcome::Reply {
            text: "finished".into(),
            blocks: Vec::new(),
            input_tokens: 1,
            output_tokens: 1,
        },
        gate: None,
    };
    let response = runtime
        .run_turn(fake_turn_input(&engine, Arc::new(AtomicBool::new(false))))
        .await
        .unwrap();
    assert!(matches!(response, TurnOutcome::Reply { .. }));
    // Simulate worker A crashing after runtime completion but before the durable finish write.

    drop(engine);
    let engine = persistent_test_engine(data_dir);
    let reclaimed = engine
        .storage
        .claim_next_execution("runtime-reclaim-claim-b", "worker-b", now + 12, 10)
        .unwrap()
        .value
        .unwrap();
    assert_eq!(reclaimed.id, queued.id);
    assert!(reclaimed.lease_generation > first_claim.lease_generation);
    let retry_response = runtime
        .run_turn(fake_turn_input(&engine, Arc::new(AtomicBool::new(false))))
        .await
        .unwrap();
    assert!(matches!(retry_response, TurnOutcome::Reply { .. }));
    engine
        .storage
        .finish_execution_attempt(
            "runtime-reclaim-finish-b",
            &reclaimed.id,
            "worker-b",
            reclaimed.lease_generation,
            ExecutionAttemptStatus::Succeeded,
            now + 13,
        )
        .unwrap();
    assert!(engine
        .storage
        .finish_execution_attempt(
            "runtime-reclaim-stale-finish-a",
            &first_claim.id,
            "worker-a",
            first_claim.lease_generation,
            ExecutionAttemptStatus::Succeeded,
            now + 13,
        )
        .is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let attempts = engine.storage.list_execution_attempts(&task_id).unwrap();
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0].status, ExecutionAttemptStatus::Succeeded);
}

#[tokio::test]
async fn fake_runtime_cancellation_wins_over_a_late_success_completion() {
    let engine = test_engine();
    let task_id = create_active_task(&engine, "runtime-cancel-race").await;
    let now = test_now_ms();
    let attempt = engine
        .storage
        .enqueue_execution_attempt("runtime-cancel-enqueue", &task_id, now)
        .unwrap()
        .value;
    let claimed = engine
        .storage
        .claim_next_execution("runtime-cancel-claim", "worker-cancel", now + 1, 10_000)
        .unwrap()
        .value
        .unwrap();
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let gate = Arc::new(FakeRuntimeGate {
        started: Notify::new(),
        release: Notify::new(),
    });
    let runtime = Arc::new(FakeAttemptRuntime {
        calls: Arc::new(AtomicUsize::new(0)),
        response: TurnOutcome::Reply {
            text: "late success".into(),
            blocks: Vec::new(),
            input_tokens: 1,
            output_tokens: 1,
        },
        gate: Some(gate.clone()),
    });
    let runtime_task = {
        let runtime = runtime.clone();
        let input = fake_turn_input(&engine, cancel_flag.clone());
        tokio::spawn(async move { runtime.run_turn(input).await.unwrap() })
    };
    gate.started.notified().await;
    cancel_flag.store(true, Ordering::Relaxed);
    gate.release.notify_one();
    let outcome = runtime_task.await.unwrap();
    assert!(matches!(outcome, TurnOutcome::Cancelled));

    engine
        .storage
        .finish_execution_attempt(
            "runtime-cancel-finish",
            &attempt.id,
            "worker-cancel",
            claimed.lease_generation,
            ExecutionAttemptStatus::Failed,
            now + 2,
        )
        .unwrap();
    assert!(engine
        .storage
        .finish_execution_attempt(
            "runtime-cancel-late-success",
            &attempt.id,
            "worker-cancel",
            claimed.lease_generation,
            ExecutionAttemptStatus::Succeeded,
            now + 3,
        )
        .is_err());
    let stored = engine.storage.list_execution_attempts(&task_id).unwrap();
    assert_eq!(stored[0].status, ExecutionAttemptStatus::Failed);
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
        .retry_execution_attempt(
            "engine-retry",
            &attempt.id,
            "worker-engine",
            claimed.lease_generation,
        )
        .unwrap();
    assert_eq!(finished.status, ExecutionAttemptStatus::Failed);
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ExecutionAttemptFinished {
            status: ExecutionAttemptStatus::Failed,
            ..
        }
    ));
    assert!(matches!(
        events.recv().await.unwrap().event,
        DomainEvent::ExecutionAttemptQueued {
            attempt_number: 2,
            ..
        }
    ));

    let retry = engine
        .storage
        .list_execution_attempts(&task_id)
        .unwrap()
        .into_iter()
        .find(|attempt| attempt.attempt_number == 2)
        .unwrap();
    assert_eq!(retry.attempt_number, 2);

    let history = engine
        .query_snapshot(SnapshotQuery::TaskExecutionHistory {
            task_id: task_id.clone(),
        })
        .unwrap();
    let SnapshotData::TaskExecutionHistory(history) = history.data else {
        panic!("expected task execution history");
    };
    assert_eq!(history.attempts.len(), 2);
    assert_eq!(history.attempts[0].status, ExecutionAttemptStatus::Failed);
    assert_eq!(history.attempts[0].checkpoint_revision, 1);
    assert_eq!(history.attempts[1].status, ExecutionAttemptStatus::Queued);

    let detail = engine
        .query_snapshot(SnapshotQuery::ExecutionAttemptDetail {
            attempt_id: attempt.id.clone(),
            limit: Some(20),
        })
        .unwrap();
    let SnapshotData::ExecutionAttemptDetail(detail) = detail.data else {
        panic!("expected execution attempt detail");
    };
    assert_eq!(detail.events.len(), 4);
    assert!(detail.events.iter().all(|event| matches!(
        &event.event,
        DomainEvent::ExecutionAttemptQueued { .. }
            | DomainEvent::ExecutionClaimed { .. }
            | DomainEvent::ExecutionCheckpointSaved { .. }
            | DomainEvent::ExecutionAttemptFinished { .. }
    )));
    let serialized = serde_json::to_string(&detail).unwrap();
    assert!(!serialized.contains("\"stage\":\"test\""));

    let retry_detail = engine
        .query_snapshot(SnapshotQuery::ExecutionAttemptDetail {
            attempt_id: retry.id,
            limit: Some(0),
        })
        .unwrap();
    let SnapshotData::ExecutionAttemptDetail(retry_detail) = retry_detail.data else {
        panic!("expected execution attempt detail");
    };
    assert_eq!(retry_detail.events.len(), 1);
    assert!(matches!(
        retry_detail.events[0].event,
        DomainEvent::ExecutionAttemptQueued { .. }
    ));
}

#[tokio::test]
async fn fake_runtime_reply_completes_the_claimed_task_and_attempt() {
    let engine = test_engine();
    let project_id = create_project(&engine, "runtime-reply", "Runtime reply").await;
    engine
        .dispatch_command(command(
            "runtime-reply-add-agent",
            Command::AddProjectAgent {
                project_id: project_id.clone(),
                agent_id: "atlas".into(),
                role: "engineer".into(),
            },
        ))
        .await
        .unwrap();
    let created = engine
        .dispatch_command(command(
            "runtime-reply-create-task",
            create_task(
                &project_id,
                "Implement the feature",
                Some(TaskAssignee {
                    participant_id: "atlas".into(),
                    participant_kind: ParticipantKind::Agent,
                }),
            ),
        ))
        .await
        .unwrap();
    let CommandResult::Created { id: task_id } = created.result else {
        panic!("expected task id");
    };
    engine
        .dispatch_command(command(
            "runtime-reply-start-task",
            Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::InProgress,
            },
        ))
        .await
        .unwrap();
    let now = test_now_ms();
    let queued = engine
        .storage
        .enqueue_execution_attempt("runtime-reply-enqueue", &task_id, now)
        .unwrap()
        .value;
    let claimed = engine
        .storage
        .claim_next_execution("runtime-reply-claim", "worker-reply", now + 1, 10_000)
        .unwrap()
        .value
        .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let runtime = FakeAttemptRuntime {
        calls: calls.clone(),
        response: TurnOutcome::Reply {
            text: "The feature is complete.".into(),
            blocks: Vec::new(),
            input_tokens: 5,
            output_tokens: 4,
        },
        gate: None,
    };

    let finished = engine
        .execute_claimed_execution_with_runtime(
            &queued.id,
            "worker-reply",
            claimed.lease_generation,
            &runtime,
        )
        .await
        .unwrap();

    assert_eq!(finished.status, ExecutionAttemptStatus::Succeeded);
    assert_eq!(
        engine.storage.get_task(&task_id).unwrap().unwrap().status,
        TaskStatus::Succeeded
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn engine_runs_next_queued_task_through_its_agent_runtime() {
    let engine = test_engine();
    let (_, task_id) = create_assigned_active_task(&engine, "runtime-next").await;
    engine
        .enqueue_execution_attempt("runtime-next-enqueue", &task_id)
        .unwrap();

    let finished = engine
        .run_next_execution("worker-native", 30_000)
        .await
        .unwrap()
        .expect("queued execution");

    assert_eq!(finished.status, ExecutionAttemptStatus::Succeeded);
    assert_eq!(
        engine.storage.get_task(&task_id).unwrap().unwrap().status,
        TaskStatus::Succeeded
    );
}

#[tokio::test]
async fn retryable_runtime_errors_queue_a_durable_backoff_attempt() {
    let engine = test_engine();
    let (_, task_id) = create_assigned_active_task(&engine, "runtime-retry").await;
    let now = test_now_ms();
    let first = engine
        .storage
        .enqueue_execution_attempt("runtime-retry-enqueue", &task_id, now)
        .unwrap()
        .value;
    let claim = engine
        .storage
        .claim_next_execution("runtime-retry-claim", "worker-retry", now + 1, 10_000)
        .unwrap()
        .value
        .unwrap();
    let runtime = FakeFailingRuntime {
        error: CoreError::transport("temporary provider outage", true),
    };

    let failed = engine
        .execute_claimed_execution_with_runtime(
            &first.id,
            "worker-retry",
            claim.lease_generation,
            &runtime,
        )
        .await
        .unwrap();

    assert_eq!(failed.status, ExecutionAttemptStatus::Failed);
    let attempts = engine.storage.list_execution_attempts(&task_id).unwrap();
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[1].status, ExecutionAttemptStatus::Queued);
    assert!(attempts[1].available_at_ms >= now + 1_000);
    assert_eq!(
        engine.storage.get_task(&task_id).unwrap().unwrap().status,
        TaskStatus::InProgress
    );
}

#[tokio::test]
async fn runtime_handoff_waits_for_child_then_resumes_supervisor() {
    let engine = test_engine();
    let (_, task_id) = create_assigned_active_task(&engine, "runtime-handoff").await;
    let now = test_now_ms();
    let parent_attempt = engine
        .storage
        .enqueue_execution_attempt("runtime-handoff-parent-enqueue", &task_id, now)
        .unwrap()
        .value;
    let parent_claim = engine
        .storage
        .claim_next_execution(
            "runtime-handoff-parent-claim",
            "worker-parent",
            now + 1,
            10_000,
        )
        .unwrap()
        .value
        .unwrap();
    let handoff_runtime = FakeAttemptRuntime {
        calls: Arc::new(AtomicUsize::new(0)),
        response: TurnOutcome::HandOff {
            target_agent_id: "atlas".into(),
            task: "Implement the delegated module.".into(),
        },
        gate: None,
    };

    let waiting = engine
        .execute_claimed_execution_with_runtime(
            &parent_attempt.id,
            "worker-parent",
            parent_claim.lease_generation,
            &handoff_runtime,
        )
        .await
        .unwrap();
    assert_eq!(waiting.status, ExecutionAttemptStatus::AwaitingChildren);

    let children = engine.storage.list_task_children(&task_id).unwrap();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].status, TaskStatus::InProgress);
    let child_id = children[0].id.clone();
    let child_attempt = engine
        .storage
        .list_execution_attempts(&child_id)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let child_claim = engine
        .storage
        .claim_next_execution(
            "runtime-handoff-child-claim",
            "worker-child",
            test_now_ms() + 1,
            10_000,
        )
        .unwrap()
        .value
        .unwrap();
    let child_runtime = FakeAttemptRuntime {
        calls: Arc::new(AtomicUsize::new(0)),
        response: TurnOutcome::Reply {
            text: "The delegated module is complete.".into(),
            blocks: Vec::new(),
            input_tokens: 3,
            output_tokens: 4,
        },
        gate: None,
    };
    let child_finished = engine
        .execute_claimed_execution_with_runtime(
            &child_attempt.id,
            "worker-child",
            child_claim.lease_generation,
            &child_runtime,
        )
        .await
        .unwrap();
    assert_eq!(child_finished.status, ExecutionAttemptStatus::Succeeded);
    assert_eq!(
        engine
            .storage
            .get_execution_attempt(&parent_attempt.id)
            .unwrap()
            .unwrap()
            .status,
        ExecutionAttemptStatus::Queued
    );

    let resumed_parent = engine
        .storage
        .claim_next_execution(
            "runtime-handoff-parent-reclaim",
            "worker-parent",
            test_now_ms() + 1,
            10_000,
        )
        .unwrap()
        .value
        .unwrap();
    let finish_runtime = FakeAttemptRuntime {
        calls: Arc::new(AtomicUsize::new(0)),
        response: TurnOutcome::Reply {
            text: "The delegated work is integrated.".into(),
            blocks: Vec::new(),
            input_tokens: 2,
            output_tokens: 3,
        },
        gate: None,
    };
    engine
        .execute_claimed_execution_with_runtime(
            &parent_attempt.id,
            "worker-parent",
            resumed_parent.lease_generation,
            &finish_runtime,
        )
        .await
        .unwrap();
    assert_eq!(
        engine.storage.get_task(&task_id).unwrap().unwrap().status,
        TaskStatus::Succeeded
    );
}

#[tokio::test]
async fn task_approval_resumes_with_a_single_use_argument_scoped_grant() {
    let engine = test_engine();
    let (_, task_id) = create_assigned_active_task(&engine, "runtime-approval").await;
    let now = test_now_ms();
    let attempt = engine
        .storage
        .enqueue_execution_attempt("runtime-approval-enqueue", &task_id, now)
        .unwrap()
        .value;
    let claim = engine
        .storage
        .claim_next_execution("runtime-approval-claim", "worker-approval", now + 1, 10_000)
        .unwrap()
        .value
        .unwrap();
    let arguments = json!({"path": "./output.txt", "content": "safe"});
    let runtime = FakeApprovalRuntime {
        storage: engine.storage.clone(),
        request_id: "approval-runtime-1".into(),
        arguments: arguments.clone(),
    };

    let waiting = engine
        .execute_claimed_execution_with_runtime(
            &attempt.id,
            "worker-approval",
            claim.lease_generation,
            &runtime,
        )
        .await
        .unwrap();
    assert_eq!(waiting.status, ExecutionAttemptStatus::AwaitingApproval);
    assert_eq!(
        waiting.approval_request_id.as_deref(),
        Some("approval-runtime-1")
    );

    engine
        .dispatch_command(command(
            "runtime-approval-accept",
            Command::ResolveApproval {
                request_id: "approval-runtime-1".into(),
                decision: ApprovalDecision::Accept,
            },
        ))
        .await
        .unwrap();
    let queued = engine
        .storage
        .get_execution_attempt(&attempt.id)
        .unwrap()
        .unwrap();
    assert_eq!(queued.status, ExecutionAttemptStatus::Queued);
    assert!(engine
        .storage
        .consume_execution_approval(&task_id, &attempt.id, "atlas", "write_file", &arguments,)
        .unwrap());
    assert!(!engine
        .storage
        .consume_execution_approval(&task_id, &attempt.id, "atlas", "write_file", &arguments,)
        .unwrap());
}

#[tokio::test]
async fn declining_task_approval_fails_task_without_retrying() {
    let engine = test_engine();
    let (_, task_id) = create_assigned_active_task(&engine, "runtime-approval-decline").await;
    let now = test_now_ms();
    let attempt = engine
        .storage
        .enqueue_execution_attempt("runtime-approval-decline-enqueue", &task_id, now)
        .unwrap()
        .value;
    let claim = engine
        .storage
        .claim_next_execution(
            "runtime-approval-decline-claim",
            "worker-approval-decline",
            now + 1,
            10_000,
        )
        .unwrap()
        .value
        .unwrap();
    let runtime = FakeApprovalRuntime {
        storage: engine.storage.clone(),
        request_id: "approval-runtime-decline".into(),
        arguments: json!({"path": "./output.txt"}),
    };
    engine
        .execute_claimed_execution_with_runtime(
            &attempt.id,
            "worker-approval-decline",
            claim.lease_generation,
            &runtime,
        )
        .await
        .unwrap();
    engine
        .dispatch_command(command(
            "runtime-approval-decline-command",
            Command::ResolveApproval {
                request_id: "approval-runtime-decline".into(),
                decision: ApprovalDecision::Decline,
            },
        ))
        .await
        .unwrap();

    assert_eq!(
        engine.storage.get_task(&task_id).unwrap().unwrap().status,
        TaskStatus::Failed
    );
    assert_eq!(
        engine
            .storage
            .get_execution_attempt(&attempt.id)
            .unwrap()
            .unwrap()
            .status,
        ExecutionAttemptStatus::Failed
    );
    assert_eq!(
        engine
            .storage
            .list_execution_attempts(&task_id)
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn task_cancellation_stops_the_running_runtime_and_fences_its_result() {
    let engine = test_engine();
    let (_, task_id) = create_assigned_active_task(&engine, "runtime-cancel").await;
    let now = test_now_ms();
    let attempt = engine
        .storage
        .enqueue_execution_attempt("runtime-cancel-worker-enqueue", &task_id, now)
        .unwrap()
        .value;
    let claim = engine
        .storage
        .claim_next_execution(
            "runtime-cancel-worker-claim",
            "worker-cancel",
            now + 1,
            10_000,
        )
        .unwrap()
        .value
        .unwrap();
    let gate = Arc::new(FakeRuntimeGate {
        started: Notify::new(),
        release: Notify::new(),
    });
    let runtime = Arc::new(FakeAttemptRuntime {
        calls: Arc::new(AtomicUsize::new(0)),
        response: TurnOutcome::Reply {
            text: "this must not overwrite cancellation".into(),
            blocks: Vec::new(),
            input_tokens: 1,
            output_tokens: 1,
        },
        gate: Some(gate.clone()),
    });
    let execution = {
        let engine = engine.clone();
        let runtime = runtime.clone();
        let attempt_id = attempt.id.clone();
        tokio::spawn(async move {
            engine
                .execute_claimed_execution_with_runtime(
                    &attempt_id,
                    "worker-cancel",
                    claim.lease_generation,
                    runtime.as_ref(),
                )
                .await
        })
    };
    gate.started.notified().await;
    engine
        .dispatch_command(command(
            "runtime-cancel-task",
            Command::SetTaskStatus {
                task_id: task_id.clone(),
                status: TaskStatus::Cancelled,
            },
        ))
        .await
        .unwrap();
    gate.release.notify_one();
    let cancelled_attempt = execution.await.unwrap().unwrap();

    assert_eq!(cancelled_attempt.status, ExecutionAttemptStatus::Cancelled);
    assert_eq!(
        engine.storage.get_task(&task_id).unwrap().unwrap().status,
        TaskStatus::Cancelled
    );
}

#[tokio::test]
async fn cancelling_a_supervisor_cancels_unfinished_delegated_tasks() {
    let engine = test_engine();
    let (_, parent_id) = create_assigned_active_task(&engine, "cancel-tree").await;
    let child_id = create_subtask(
        &engine,
        "cancel-tree-child",
        &parent_id,
        "Delegated work",
        Some(TaskAssignee {
            participant_id: "atlas".into(),
            participant_kind: ParticipantKind::Agent,
        }),
    )
    .await;
    engine
        .dispatch_command(command(
            "cancel-tree-dispatch",
            Command::DispatchReadySubtasks {
                parent_task_id: parent_id.clone(),
            },
        ))
        .await
        .unwrap();
    let parent_attempt = engine
        .storage
        .enqueue_execution_attempt("cancel-tree-parent-attempt", &parent_id, test_now_ms())
        .unwrap()
        .value;
    let child_attempt = engine
        .storage
        .list_execution_attempts(&child_id)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();

    engine
        .dispatch_command(command(
            "cancel-tree-parent",
            Command::SetTaskStatus {
                task_id: parent_id.clone(),
                status: TaskStatus::Cancelled,
            },
        ))
        .await
        .unwrap();

    assert_eq!(
        engine.storage.get_task(&parent_id).unwrap().unwrap().status,
        TaskStatus::Cancelled
    );
    assert_eq!(
        engine.storage.get_task(&child_id).unwrap().unwrap().status,
        TaskStatus::Cancelled
    );
    assert_eq!(
        engine
            .storage
            .get_execution_attempt(&parent_attempt.id)
            .unwrap()
            .unwrap()
            .status,
        ExecutionAttemptStatus::Cancelled
    );
    assert_eq!(
        engine
            .storage
            .get_execution_attempt(&child_attempt.id)
            .unwrap()
            .unwrap()
            .status,
        ExecutionAttemptStatus::Cancelled
    );
}

#[tokio::test]
async fn failed_delegated_child_fails_supervisor_and_cancels_siblings() {
    let engine = test_engine();
    let (_, parent_id) = create_assigned_active_task(&engine, "failed-child-tree").await;
    let now = test_now_ms();
    let parent_attempt = engine
        .storage
        .enqueue_execution_attempt("failed-child-parent-attempt", &parent_id, now)
        .unwrap()
        .value;
    let parent_claim = engine
        .storage
        .claim_next_execution(
            "failed-child-parent-claim",
            "worker-parent",
            now + 1,
            10_000,
        )
        .unwrap()
        .value
        .unwrap();
    let child_assignee = Some(TaskAssignee {
        participant_id: "atlas".into(),
        participant_kind: ParticipantKind::Agent,
    });
    let first_child = create_subtask(
        &engine,
        "failed-child-first",
        &parent_id,
        "First delegated task",
        child_assignee.clone(),
    )
    .await;
    let sibling = create_subtask(
        &engine,
        "failed-child-sibling",
        &parent_id,
        "Sibling delegated task",
        child_assignee,
    )
    .await;
    engine
        .dispatch_command(command(
            "failed-child-dispatch",
            Command::DispatchReadySubtasks {
                parent_task_id: parent_id.clone(),
            },
        ))
        .await
        .unwrap();
    engine
        .storage
        .await_execution_children(
            "failed-child-parent-wait",
            &parent_attempt.id,
            "worker-parent",
            parent_claim.lease_generation,
            &first_child,
            now + 2,
        )
        .unwrap();

    let child_claimed_at = test_now_ms() + 1;
    let child_claim = engine
        .storage
        .claim_next_execution(
            "failed-child-claim",
            "worker-child",
            child_claimed_at,
            10_000,
        )
        .unwrap()
        .value
        .unwrap();
    let first_attempt = engine
        .storage
        .get_execution_attempt(&child_claim.id)
        .unwrap()
        .unwrap();
    let unfinished_sibling_id = if child_claim.task_id == first_child {
        sibling.clone()
    } else {
        first_child.clone()
    };
    engine
        .storage
        .finish_execution_attempt(
            "failed-child-finish",
            &first_attempt.id,
            "worker-child",
            child_claim.lease_generation,
            ExecutionAttemptStatus::Failed,
            child_claimed_at + 1,
        )
        .unwrap();

    assert_eq!(
        engine.storage.get_task(&parent_id).unwrap().unwrap().status,
        TaskStatus::Failed
    );
    assert_eq!(
        engine
            .storage
            .get_task(&unfinished_sibling_id)
            .unwrap()
            .unwrap()
            .status,
        TaskStatus::Cancelled
    );
    assert_eq!(
        engine
            .storage
            .get_execution_attempt(&parent_attempt.id)
            .unwrap()
            .unwrap()
            .status,
        ExecutionAttemptStatus::Failed
    );
}

#[tokio::test]
async fn accepted_execution_approval_is_recovered_after_engine_restart() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().to_path_buf();
    let engine = persistent_test_engine(data_dir.clone());
    let (_, task_id) = create_assigned_active_task(&engine, "approval-recovery").await;
    let now = test_now_ms();
    let attempt = engine
        .storage
        .enqueue_execution_attempt("approval-recovery-enqueue", &task_id, now)
        .unwrap()
        .value;
    let claim = engine
        .storage
        .claim_next_execution(
            "approval-recovery-claim",
            "worker-approval",
            now + 1,
            10_000,
        )
        .unwrap()
        .value
        .unwrap();
    let arguments = json!({"path": "./artifact.txt"});
    let conversation_id = format!("task-{task_id}");
    let thread_id = format!("task-thread-{task_id}");
    engine
        .storage
        .insert_approval(
            "approval-recovery-request",
            "atlas",
            &conversation_id,
            &thread_id,
            "write_file",
            "Write an artifact.",
            Some("./artifact.txt"),
            Some(&task_id),
            Some(&attempt.id),
            Some(&arguments),
        )
        .unwrap();
    engine
        .storage
        .await_execution_approval(
            "approval-recovery-wait",
            &attempt.id,
            "worker-approval",
            claim.lease_generation,
            "approval-recovery-request",
            now + 2,
        )
        .unwrap();
    engine
        .storage
        .resolve_approval("approval-recovery-request", ApprovalDecision::Accept)
        .unwrap()
        .expect("pending approval");

    drop(engine);
    let reopened = persistent_test_engine(data_dir);
    let recovered = reopened
        .storage
        .get_execution_attempt(&attempt.id)
        .unwrap()
        .unwrap();
    assert_eq!(recovered.status, ExecutionAttemptStatus::Queued);
    assert!(recovered.available_at_ms >= now + 2);
}
