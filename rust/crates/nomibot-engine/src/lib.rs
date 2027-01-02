//! Top-level command-driven NomiBot Engine orchestrating Storage, LLM providers,
//! Pluggability (Tools/MCP/Skills/Context/Memory), Core Agent + ACP runtimes,
//! The Scout, and the Remote Control Host Gateway.

mod automation;
mod crew;
mod overview;
mod packages;
mod production;
mod project_files;
mod project_run;
mod projects;
mod reference;
mod studio;

pub use crew::base_name;
pub use projects::{ProjectRequest, StartedProject};
pub use project_run::{is_local_address, ProjectRun, RunState, RunTarget};

use async_trait::async_trait;
use nomibot_agent::{
    make_assistant_message, AcpCliRuntime, AgentRuntime, NativeEngineRuntime, TaskExecutionContext,
    TurnInput, TurnOutcome,
};
use nomibot_core::*;
use nomibot_host_gateway::GatewayEnginePort;
use nomibot_llm::{build_provider_from_config, FakeLlmProvider, LlmProvider, LocalHashEmbedding};
use nomibot_plugins::{
    build_plugin_http_client, install_plugin_bundle, register_builtin_tools, register_custom_tool,
    register_default_context_providers, sync_mcp_server_tools, uninstall_plugin_bundle,
    ContextRegistry, InMemorySecretStore, IncomingMcpServer, ProductionRegistry, SecretStore, SkillEngine,
    ToolRegistry,
};
use nomibot_scout::{
    run_routine, Clock, FollowUpWatcher, ScoutAgentPort, SystemClock,
};
use nomibot_storage::{hash_token, now_ms, AgentTableSandbox, ExecutionOperation, Storage};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub host_id: String,
    pub host_name: String,
    pub data_dir: PathBuf,
    pub listen_addr: String,
}

impl EngineConfig {
    pub fn default_desktop() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let data_dir = PathBuf::from(home).join(".nomibot");
        let host_name = std::env::var("USER")
            .map(|u| format!("{u}'s Computer"))
            .unwrap_or_else(|_| "NomiBot Desktop".into());
        Self {
            host_id: uuid::Uuid::new_v4().to_string(),
            host_name,
            data_dir,
            listen_addr: "127.0.0.1:7420".into(),
        }
    }
}

pub struct NomiBotEngine {
    pub config: EngineConfig,
    pub storage: Storage,
    pub secrets: Arc<dyn SecretStore>,
    pub tools: ToolRegistry,
    /// Overrides or adds to the built-in deliverable adapters.
    pub production: ProductionRegistry,
    pub skills: Arc<SkillEngine>,
    pub context: ContextRegistry,
    pub mcp_server: Arc<IncomingMcpServer>,
    pub watcher: Arc<FollowUpWatcher>,
    http: reqwest::Client,
    events_tx: broadcast::Sender<DomainEventEnvelope>,
    live_tx: broadcast::Sender<LiveNotification>,
    phases: Arc<Mutex<HashMap<String, AgentPhase>>>,
    cancel_flags: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    override_provider: Option<Arc<dyn LlmProvider>>,
    started_at_ms: u64,
    active_pairing: Arc<Mutex<Option<(String, u64)>>>,
    project_runs: project_run::ProjectRuns,
}

impl NomiBotEngine {
    pub fn open(
        config: EngineConfig,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Arc<Self>, CoreError> {
        let storage = Storage::open_at(&config.data_dir)?;
        Self::from_storage(config, storage, secrets, None)
    }

    pub fn open_in_memory_with_provider(
        config: EngineConfig,
        provider: Arc<dyn LlmProvider>,
    ) -> Result<Arc<Self>, CoreError> {
        let storage = Storage::open_in_memory()?;
        Self::from_storage(config, storage, InMemorySecretStore::new(), Some(provider))
    }

    /// Like `open`, but every agent uses `provider`.
    pub fn open_with_provider(
        config: EngineConfig,
        secrets: Arc<dyn SecretStore>,
        provider: Arc<dyn LlmProvider>,
    ) -> Result<Arc<Self>, CoreError> {
        let storage = Storage::open_at(&config.data_dir)?;
        Self::from_storage(config, storage, secrets, Some(provider))
    }

    fn from_storage(
        config: EngineConfig,
        storage: Storage,
        secrets: Arc<dyn SecretStore>,
        override_provider: Option<Arc<dyn LlmProvider>>,
    ) -> Result<Arc<Self>, CoreError> {
        let legacy_credentials = storage.legacy_provider_credentials_for_migration()?;
        for (reference, value) in &legacy_credentials {
            secrets.write(reference, value);
        }
        let credentials_verified = legacy_credentials
            .iter()
            .all(|(reference, value)| secrets.read(reference).as_deref() == Some(value.as_str()));
        if secrets.supports_secure_persistence() && credentials_verified {
            storage.clear_legacy_provider_credentials()?;
        }

        let tools = ToolRegistry::new();
        let skills = Arc::new(SkillEngine::default_with_home(storage.clone()));
        register_builtin_tools(&tools, storage.clone(), skills.clone());
        let context = ContextRegistry::new();
        register_default_context_providers(&context, storage.clone());
        let http = build_plugin_http_client(30);
        let mcp_server = Arc::new(IncomingMcpServer::new(storage.clone()));
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let watcher = Arc::new(FollowUpWatcher::new(storage.clone(), clock));
        let (events_tx, _) = broadcast::channel(512);
        let (live_tx, _) = broadcast::channel(1024);

        let _ = storage.recover_stale_queue();
        let _ = storage.close_interrupted_workflow_runs(now_ms());

        // Reload persisted custom tools
        if let Ok(saved_tools) = storage.list_custom_tools() {
            for t in saved_tools {
                let _ = register_custom_tool(&tools, t, http.clone(), secrets.clone());
            }
        }

        let engine = Arc::new(Self {
            config,
            storage,
            secrets,
            tools,
            production: ProductionRegistry::default(),
            skills,
            context,
            mcp_server,
            watcher,
            http,
            events_tx,
            live_tx,
            phases: Arc::new(Mutex::new(HashMap::new())),
            cancel_flags: Arc::new(Mutex::new(HashMap::new())),
            project_runs: Default::default(),
            override_provider,
            started_at_ms: now_ms(),
            active_pairing: Arc::new(Mutex::new(None)),
        });
        for event in engine
            .storage
            .recover_resolved_execution_approvals(now_ms())?
        {
            engine.publish_event(event);
        }
        // An hour comfortably outlasts any in-flight artifact write.
        if let Err(error) = engine
            .storage
            .collect_orphan_artifact_blobs(std::time::Duration::from_secs(3600))
        {
            tracing::warn!("artifact cleanup skipped: {error}");
        }
        engine.seed_defaults_if_empty();
        let _ = engine.storage.recover_studio_chats();
        Ok(engine)
    }

    fn seed_defaults_if_empty(&self) {
        if !self.storage.list_agents().unwrap_or_default().is_empty() {
            return;
        }
        let now = now_ms();
        let ws_root = self.config.data_dir.join("workspaces");

        // Seed default providers (users add keys or switch to local Ollama)
        let _ = self.storage.upsert_provider(&ProviderConfig {
            id: "ollama".into(),
            label: "Ollama (Local)".into(),
            kind: ProviderKind::Ollama,
            base_url: "http://127.0.0.1:11434/v1".into(),
            default_model: "llama3.2".into(),
            api_key_secret: None,
            api_key_inline: None,
            enabled: true,
        });
        let _ = self.storage.upsert_provider(&ProviderConfig {
            id: "anthropic".into(),
            label: "Anthropic".into(),
            kind: ProviderKind::Anthropic,
            base_url: "https://api.anthropic.com".into(),
            default_model: "claude-sonnet-4-20250514".into(),
            api_key_secret: Some("ANTHROPIC_API_KEY".into()),
            api_key_inline: None,
            enabled: true,
        });
        let _ = self.storage.upsert_provider(&ProviderConfig {
            id: "openai".into(),
            label: "OpenAI".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".into(),
            default_model: "gpt-4.1".into(),
            api_key_secret: Some("OPENAI_API_KEY".into()),
            api_key_inline: None,
            enabled: true,
        });
        let _ = self.storage.upsert_provider(&ProviderConfig {
            id: "gemini".into(),
            label: "Google Gemini".into(),
            kind: ProviderKind::Gemini,
            base_url: "https://generativelanguage.googleapis.com".into(),
            default_model: "gemini-2.5-pro".into(),
            api_key_secret: Some("GEMINI_API_KEY".into()),
            api_key_inline: None,
            enabled: true,
        });

        let starters = [
            (
                "atlas",
                "Atlas",
                "Primary Agent & Coordinator",
                "#4F46E5",
                "You are Atlas, a calm, local-first AI coordinator. Break complex work into clear steps, use tools directly, and collaborate with specialists when helpful.",
            ),
            (
                "scout",
                "Scout",
                "Proactive Researcher & Watcher",
                "#0D9488",
                "You are Scout, a focused research and monitoring agent. Surface deadlines, verify facts, keep concise summaries, and draft useful next steps.",
            ),
            (
                "forge",
                "Forge",
                "Coding & Systems Builder",
                "#D97706",
                "You are Forge, a pragmatic software engineer. Inspect files before editing, write clean minimal changes, and verify every fix.",
            ),
        ];

        for (id, name, title, color, soul) in starters {
            let ws = ws_root.join(id);
            let _ = std::fs::create_dir_all(&ws);
            let profile = AgentProfile {
                id: id.into(),
                name: name.into(),
                title: title.into(),
                avatar_seed: id.into(),
                accent_color: color.into(),
                system_soul: soul.into(),
                base_soul_id: None,
                workspace_dir: ws.to_string_lossy().to_string(),
                runtime_kind: AgentRuntimeKind::Native,
                acp_flavor: None,
                acp_command: None,
                provider_id: "ollama".into(),
                model_id: "llama3.2".into(),
                permission_level: PermissionLevel::Confined,
                pinned: id == "atlas",
                hidden: false,
                uses_memory: true,
                max_tool_turns: 12,
                enabled_tools: vec![],
                enabled_mcp_servers: vec![],
                created_at_ms: now,
                updated_at_ms: now,
            };
            let _ = self.storage.upsert_agent(&profile);
            let _ = self.storage.ensure_main_thread(id);
        }

        // Seed one shared channel so multi-agent collaboration is ready out of the box
        let _ = self.storage.upsert_channel(&ChannelView {
            id: "launch-room".into(),
            name: "Launch Room".into(),
            topic: "Shared workspace where Atlas, Scout, and Forge collaborate".into(),
            owner_agent_id: Some("atlas".into()),
            member_agent_ids: vec!["atlas".into(), "scout".into(), "forge".into()],
            archived: false,
            created_at_ms: now,
            updated_at_ms: now,
        });

        // Seed one starter skill in the local library
        let _ = self.skills.install_local_skill(
            "concise-brief",
            "---\nname: Concise Brief\ndescription: Summarize findings into crisp bullets with clear next actions.\n---\nLead with the conclusion, list at most 5 bullets, and end with the single recommended next step.\n",
            &[],
            None,
        );
    }

    pub fn emit_event(&self, event: DomainEvent) -> u64 {
        match self.storage.append_event(event, now_ms()) {
            Ok(env) => {
                let seq = env.seq;
                self.publish_event(env);
                seq
            }
            Err(_) => self.storage.latest_seq().unwrap_or(0),
        }
    }

    /// Tells an agent still working on a task to stop.
    fn stop_task(&self, task_id: &str) {
        self.cancel_flag_for(task_id).store(true, Ordering::Relaxed);
    }

    /// Lets the steps of a stopped plan run again. An agent that is still stopping keeps its own
    /// request to stop.
    fn forget_stop_requests(&self, plan_id: &str) -> Result<(), CoreError> {
        let stopped =
            |task: &Task| matches!(task.status, TaskStatus::Failed | TaskStatus::Cancelled);
        if self.storage.get_task(plan_id)?.as_ref().is_some_and(stopped) {
            let steps = self.storage.list_task_children(plan_id)?;
            let mut flags = self.cancel_flags.lock().unwrap();
            for step in steps {
                flags.remove(&step.id);
            }
        }
        Ok(())
    }

    fn publish_event(&self, event: DomainEventEnvelope) {
        if let DomainEvent::TaskStatusChanged {
            task_id,
            to: TaskStatus::Cancelled | TaskStatus::Failed,
            ..
        } = &event.event
        {
            // Stops an agent still working on a task that was cancelled with its plan.
            self.stop_task(task_id);
        }
        let _ = self.events_tx.send(event);
    }

    fn publish_execution_operation<T>(&self, mut operation: ExecutionOperation<T>) -> T {
        let mut events = std::mem::take(&mut operation.additional_events);
        if let Some(event) = operation.event.take() {
            events.push(event);
        }
        events.sort_by_key(|event| event.seq);
        for event in events {
            self.publish_event(event);
        }
        operation.value
    }

    pub fn enqueue_execution_attempt(
        &self,
        operation_id: &str,
        task_id: &str,
    ) -> Result<ExecutionAttempt, CoreError> {
        let operation = self
            .storage
            .enqueue_execution_attempt(operation_id, task_id, now_ms())?;
        Ok(self.publish_execution_operation(operation))
    }

    pub fn claim_next_execution(
        &self,
        operation_id: &str,
        worker_id: &str,
        lease_duration_ms: u64,
    ) -> Result<Option<ExecutionAttempt>, CoreError> {
        let operation = self.storage.claim_next_execution(
            operation_id,
            worker_id,
            now_ms(),
            lease_duration_ms,
        )?;
        Ok(self.publish_execution_operation(operation))
    }

    pub fn renew_execution_lease(
        &self,
        operation_id: &str,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
        lease_duration_ms: u64,
    ) -> Result<ExecutionAttempt, CoreError> {
        let operation = self.storage.renew_execution_lease(
            operation_id,
            attempt_id,
            worker_id,
            lease_generation,
            now_ms(),
            lease_duration_ms,
        )?;
        Ok(self.publish_execution_operation(operation))
    }

    pub fn save_execution_checkpoint(
        &self,
        operation_id: &str,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
        expected_revision: u64,
        checkpoint: &Value,
    ) -> Result<ExecutionAttempt, CoreError> {
        let operation = self.storage.save_execution_checkpoint(
            operation_id,
            attempt_id,
            worker_id,
            lease_generation,
            expected_revision,
            checkpoint,
            now_ms(),
        )?;
        Ok(self.publish_execution_operation(operation))
    }

    pub fn finish_execution_attempt(
        &self,
        operation_id: &str,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
        status: ExecutionAttemptStatus,
    ) -> Result<ExecutionAttempt, CoreError> {
        let operation = self.storage.finish_execution_attempt(
            operation_id,
            attempt_id,
            worker_id,
            lease_generation,
            status,
            now_ms(),
        )?;
        Ok(self.publish_execution_operation(operation))
    }

    pub fn retry_execution_attempt(
        &self,
        operation_id: &str,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
    ) -> Result<ExecutionAttempt, CoreError> {
        let operation = self.storage.retry_execution_attempt(
            operation_id,
            attempt_id,
            worker_id,
            lease_generation,
            now_ms(),
        )?;
        Ok(self.publish_execution_operation(operation))
    }

    pub async fn execute_claimed_execution_with_runtime(
        &self,
        attempt_id: &str,
        worker_id: &str,
        lease_generation: u64,
        runtime: &dyn AgentRuntime,
    ) -> Result<ExecutionAttempt, CoreError> {
        let started_at_ms = now_ms();
        let attempt = self
            .storage
            .get_execution_attempt(attempt_id)?
            .ok_or_else(|| {
                CoreError::not_found(
                    "execution attempt",
                    attempt_id,
                    "Execution attempt not found.",
                )
            })?;
        if attempt.status != ExecutionAttemptStatus::Running
            || attempt.lease_owner.as_deref() != Some(worker_id)
            || attempt.lease_generation != lease_generation
            || attempt
                .lease_expires_at_ms
                .is_none_or(|expires| expires <= started_at_ms)
        {
            return Err(CoreError::conflict(
                "This worker no longer owns the execution lease.",
                None,
            ));
        }
        let task = self
            .storage
            .get_task(&attempt.task_id)?
            .ok_or_else(|| CoreError::not_found("task", &attempt.task_id, "Task not found."))?;
        if task.status != TaskStatus::InProgress {
            return Err(CoreError::conflict(
                "Only an in-progress task can be executed.",
                None,
            ));
        }
        let assignee = task.assignee.as_ref().ok_or_else(|| {
            CoreError::validation(
                Some("assignee"),
                "An execution task must be assigned to an agent.",
            )
        })?;
        if assignee.participant_kind != ParticipantKind::Agent {
            return Err(CoreError::validation(
                Some("assignee"),
                "Execution tasks must be assigned to an agent.",
            ));
        }
        let mut agent = self
            .storage
            .get_agent(&assignee.participant_id)?
            .ok_or_else(|| {
                CoreError::not_found(
                    "agent",
                    &assignee.participant_id,
                    "The assigned agent no longer exists.",
                )
            })?;
        let conversation_id = format!("task-{}", task.id);
        let thread_id = format!("task-thread-{}", task.id);
        let children = self.storage.list_task_children(&task.id)?;
        let child_context = if children.is_empty() {
            String::new()
        } else {
            let summaries = children
                .iter()
                .map(|child| format!("- {} ({:?})", child.title, child.status))
                .collect::<Vec<_>>()
                .join("\n");
            format!("\n\nDelegated task status:\n{summaries}")
        };
        let folder = self.enter_project_folder(&task.project_id, &mut agent);
        let user_text = format!(
            "Task: {}\n\n{}{}{}{}",
            task.title,
            task.description,
            folder.as_deref().unwrap_or_default(),
            child_context,
            self.task_reference(&task, &agent.id)?
        );
        if self.already_delivered(&attempt)? {
            let operation = self.storage.finish_execution_attempt(
                &format!("task-finish-{attempt_id}-{lease_generation}"),
                attempt_id,
                worker_id,
                lease_generation,
                ExecutionAttemptStatus::Succeeded,
                now_ms(),
            )?;
            return Ok(self.publish_execution_operation(operation));
        }
        let cancel_flag = self.cancel_flag_for(&task.id);
        self.set_phase(&agent.id, AgentPhase::Thinking);
        let input = TurnInput {
            agent: agent.clone(),
            conversation_id: conversation_id.clone(),
            thread_id: thread_id.clone(),
            user_text,
            skill_tags: Vec::new(),
            context_refs: Vec::new(),
            execution_context: Some(TaskExecutionContext {
                task_id: task.id.clone(),
                attempt_id: attempt.id.clone(),
            }),
            cancel_flag,
        };
        let mut result = match folder {
            Ok(_) => {
                self.count_request(&agent);
                runtime.run_turn(input).await
            }
            Err(error) => Err(error),
        };
        if let Ok(TurnOutcome::Reply { text, blocks, .. }) = &result {
            // Save the reply first so a failed production can be understood and retried.
            let message = make_assistant_message(
                &conversation_id,
                &thread_id,
                &agent,
                text.clone(),
                blocks.clone(),
            );
            self.storage.append_message(&message)?;
            self.emit_event(DomainEvent::MessagePosted {
                conversation_id: conversation_id.clone(),
                thread_id: thread_id.clone(),
                message_id: message.id,
            });
            if let Err(error) = self.deliver(&attempt, &task, &agent.id, text).await {
                result = Err(error);
            }
        }

        match result {
            Ok(TurnOutcome::Reply { .. }) => {
                self.set_phase(&agent.id, AgentPhase::Idle);
                let operation = self.storage.finish_execution_attempt(
                    &format!("task-finish-{attempt_id}-{lease_generation}"),
                    attempt_id,
                    worker_id,
                    lease_generation,
                    ExecutionAttemptStatus::Succeeded,
                    now_ms(),
                )?;
                Ok(self.publish_execution_operation(operation))
            }
            Ok(TurnOutcome::HandOff {
                target_agent_id,
                task: child_description,
            }) => {
                let child = self.storage.apply_task_command(
                    &format!("task-handoff-{attempt_id}-{lease_generation}"),
                    &Command::CreateSubtask {
                        parent_task_id: task.id.clone(),
                        title: child_description.clone(),
                        description: child_description.clone(),
                        priority: task.priority,
                        assignee: Some(TaskAssignee {
                            participant_id: target_agent_id.clone(),
                            participant_kind: ParticipantKind::Agent,
                        }),
                    },
                    now_ms(),
                )?;
                for event in child.events {
                    self.publish_event(event);
                }
                let CommandResult::Created { id: child_task_id } = child.result else {
                    return Err(CoreError::runtime(
                        "Task handoff did not create a delegated task.",
                        false,
                    ));
                };
                let dispatch = self.storage.apply_task_command(
                    &format!("task-handoff-dispatch-{attempt_id}-{lease_generation}"),
                    &Command::DispatchReadySubtasks {
                        parent_task_id: task.id.clone(),
                    },
                    now_ms(),
                )?;
                for event in dispatch.events {
                    self.publish_event(event);
                }
                let message = make_assistant_message(
                    &conversation_id,
                    &thread_id,
                    &agent,
                    format!("Handed off work to `{target_agent_id}`."),
                    Vec::new(),
                );
                self.storage.append_message(&message)?;
                self.emit_event(DomainEvent::MessagePosted {
                    conversation_id,
                    thread_id,
                    message_id: message.id,
                });
                self.set_phase(&agent.id, AgentPhase::Idle);
                let operation = self.storage.await_execution_children(
                    &format!("task-await-children-{attempt_id}-{lease_generation}"),
                    attempt_id,
                    worker_id,
                    lease_generation,
                    &child_task_id,
                    now_ms(),
                )?;
                Ok(self.publish_execution_operation(operation))
            }
            Ok(TurnOutcome::AwaitingApproval {
                request_id,
                tool_name,
                summary,
                blocks,
                ..
            }) => {
                let message = make_assistant_message(
                    &conversation_id,
                    &thread_id,
                    &agent,
                    summary.clone(),
                    blocks,
                );
                self.storage.append_message(&message)?;
                self.emit_event(DomainEvent::ApprovalRequested {
                    request_id: request_id.clone(),
                    agent_id: agent.id.clone(),
                    conversation_id: conversation_id.clone(),
                    tool_name,
                });
                self.emit_event(DomainEvent::MessagePosted {
                    conversation_id,
                    thread_id,
                    message_id: message.id,
                });
                self.set_phase(&agent.id, AgentPhase::WaitingApproval);
                let operation = self.storage.await_execution_approval(
                    &format!("task-await-approval-{attempt_id}-{lease_generation}"),
                    attempt_id,
                    worker_id,
                    lease_generation,
                    &request_id,
                    now_ms(),
                )?;
                Ok(self.publish_execution_operation(operation))
            }
            Ok(TurnOutcome::Cancelled) => {
                let command_id = format!("task-cancelled-{attempt_id}");
                let cancelled = self.storage.apply_task_command(
                    &command_id,
                    &Command::SetTaskStatus {
                        task_id: task.id.clone(),
                        status: TaskStatus::Cancelled,
                    },
                    now_ms(),
                )?;
                for event in cancelled.events {
                    self.publish_event(event);
                }
                self.set_phase(&agent.id, AgentPhase::Stopped);
                self.storage
                    .get_execution_attempt(attempt_id)?
                    .ok_or_else(|| {
                        CoreError::not_found(
                            "execution attempt",
                            attempt_id,
                            "Execution attempt not found after cancellation.",
                        )
                    })
            }
            Ok(TurnOutcome::AwaitingAnswer { .. }) => {
                self.set_phase(&agent.id, AgentPhase::Failed);
                let operation = self.storage.finish_execution_attempt(
                    &format!("task-finish-answer-required-{attempt_id}-{lease_generation}"),
                    attempt_id,
                    worker_id,
                    lease_generation,
                    ExecutionAttemptStatus::Failed,
                    now_ms(),
                )?;
                Ok(self.publish_execution_operation(operation))
            }
            Err(error) => {
                self.set_phase(&agent.id, AgentPhase::Failed);
                let mut notice = make_assistant_message(
                    &conversation_id,
                    &thread_id,
                    &agent,
                    mask_secrets_in_text(error.user_message()),
                    Vec::new(),
                );
                notice.role = MessageRole::System;
                self.storage.append_message(&notice)?;
                self.emit_event(DomainEvent::MessagePosted {
                    conversation_id,
                    thread_id,
                    message_id: notice.id,
                });
                let operation = if matches!(
                    error,
                    CoreError::Transport {
                        retryable: true,
                        ..
                    } | CoreError::Runtime {
                        retryable: true,
                        ..
                    } | CoreError::RateLimited { .. }
                ) {
                    self.storage.retry_execution_attempt(
                        &format!("task-retry-{attempt_id}-{lease_generation}"),
                        attempt_id,
                        worker_id,
                        lease_generation,
                        now_ms(),
                    )?
                } else {
                    self.storage.finish_execution_attempt(
                        &format!("task-finish-failure-{attempt_id}-{lease_generation}"),
                        attempt_id,
                        worker_id,
                        lease_generation,
                        ExecutionAttemptStatus::Failed,
                        now_ms(),
                    )?
                };
                Ok(self.publish_execution_operation(operation))
            }
        }
    }

    pub async fn run_next_execution(
        &self,
        worker_id: &str,
        lease_duration_ms: u64,
    ) -> Result<Option<ExecutionAttempt>, CoreError> {
        let claim = self.storage.claim_next_execution(
            &format!("execution-claim-{}", uuid::Uuid::new_v4()),
            worker_id,
            now_ms(),
            lease_duration_ms,
        )?;
        let Some(claimed) = self.publish_execution_operation(claim) else {
            return Ok(None);
        };
        let task = match self.storage.get_task(&claimed.task_id)? {
            Some(task) => task,
            None => {
                let failed = self.storage.finish_execution_attempt(
                    &format!("execution-invalid-task-{}", claimed.id),
                    &claimed.id,
                    worker_id,
                    claimed.lease_generation,
                    ExecutionAttemptStatus::Failed,
                    now_ms(),
                )?;
                return Ok(Some(self.publish_execution_operation(failed)));
            }
        };
        let agent_id = task
            .assignee
            .as_ref()
            .filter(|assignee| assignee.participant_kind == ParticipantKind::Agent)
            .map(|assignee| assignee.participant_id.as_str());
        let Some(agent_id) = agent_id else {
            let failed = self.storage.finish_execution_attempt(
                &format!("execution-unassigned-{}", claimed.id),
                &claimed.id,
                worker_id,
                claimed.lease_generation,
                ExecutionAttemptStatus::Failed,
                now_ms(),
            )?;
            return Ok(Some(self.publish_execution_operation(failed)));
        };
        let agent = match self.storage.get_agent(agent_id)? {
            Some(agent) => agent,
            None => {
                let failed = self.storage.finish_execution_attempt(
                    &format!("execution-missing-agent-{}", claimed.id),
                    &claimed.id,
                    worker_id,
                    claimed.lease_generation,
                    ExecutionAttemptStatus::Failed,
                    now_ms(),
                )?;
                return Ok(Some(self.publish_execution_operation(failed)));
            }
        };
        let work = async {
            match agent.runtime_kind {
            AgentRuntimeKind::AcpCli => {
                let runtime = AcpCliRuntime::new(self.live_tx.clone());
                self.execute_claimed_execution_with_runtime(
                    &claimed.id,
                    worker_id,
                    claimed.lease_generation,
                    &runtime,
                )
                .await
            }
            AgentRuntimeKind::Native => {
                match self.resolve_provider(&agent.provider_id, &agent.model_id) {
                    Ok(provider) => {
                        let runtime = NativeEngineRuntime::new(
                            self.storage.clone(),
                            provider,
                            Arc::new(LocalHashEmbedding::default()),
                            self.tools.clone(),
                            self.skills.clone(),
                            self.context.clone(),
                            self.live_tx.clone(),
                        );
                        self.execute_claimed_execution_with_runtime(
                            &claimed.id,
                            worker_id,
                            claimed.lease_generation,
                            &runtime,
                        )
                        .await
                    }
                    Err(_) => {
                        let failed = self.storage.finish_execution_attempt(
                            &format!("execution-provider-error-{}", claimed.id),
                            &claimed.id,
                            worker_id,
                            claimed.lease_generation,
                            ExecutionAttemptStatus::Failed,
                            now_ms(),
                        )?;
                        Ok(self.publish_execution_operation(failed))
                    }
                }
            }
            }
        };
        tokio::pin!(work);
        // Long turns outlive one lease, so keep it fresh while the work runs.
        let beat = std::time::Duration::from_millis((lease_duration_ms / 3).max(1));
        loop {
            tokio::select! {
                outcome = &mut work => return outcome.map(Some),
                _ = tokio::time::sleep(beat) => {
                    // A lost lease is reported when the work tries to finish.
                    let _ = self.renew_execution_lease(
                        &format!("execution-renew-{}", uuid::Uuid::new_v4()),
                        &claimed.id,
                        worker_id,
                        claimed.lease_generation,
                        lease_duration_ms,
                    );
                }
            }
        }
    }

    pub fn has_provider_secret(&self, key_name: &str) -> bool {
        if let Some(val) = self.secrets.read(key_name) {
            if !val.trim().is_empty() {
                return true;
            }
        }
        std::env::var(key_name)
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
    }

    pub fn subscribe_events_rx(&self) -> broadcast::Receiver<DomainEventEnvelope> {
        self.events_tx.subscribe()
    }

    pub fn subscribe_live_rx(&self) -> broadcast::Receiver<LiveNotification> {
        self.live_tx.subscribe()
    }

    fn set_phase(&self, agent_id: &str, phase: AgentPhase) {
        if let Ok(mut g) = self.phases.lock() {
            g.insert(agent_id.to_owned(), phase);
        }
    }

    fn get_phase(&self, agent_id: &str) -> AgentPhase {
        self.phases
            .lock()
            .ok()
            .and_then(|g| g.get(agent_id).copied())
            .unwrap_or(AgentPhase::Idle)
    }

    fn resolve_provider(
        &self,
        provider_id: &str,
        model_id: &str,
    ) -> Result<Arc<dyn LlmProvider>, CoreError> {
        if let Some(p) = &self.override_provider {
            return Ok(p.clone());
        }
        if let Some(account) = self.storage.get_provider_account(provider_id)? {
            if !account.enabled {
                return Err(CoreError::runtime(
                    "The configured provider account is disabled.",
                    false,
                ));
            }
            let mut cfg = ProviderConfig::from(account);
            if !model_id.trim().is_empty() {
                cfg.default_model = model_id.to_owned();
            }
            let key = cfg.api_key_secret.as_deref().and_then(|reference| {
                resolve_provider_credential(self.secrets.as_ref(), reference)
            });
            return build_provider_from_config(&cfg, key).map_err(CoreError::from);
        }
        Ok(Arc::new(FakeLlmProvider::from_texts([
            "No LLM provider key is configured yet. Open Settings, then Plugins, then Providers, to add Anthropic, OpenAI, Gemini, or point at local Ollama.",
        ])))
    }

    pub(crate) fn cancel_agent_turn(&self, agent_id: &str) {
        self.cancel_flag_for(agent_id).store(true, Ordering::Relaxed);
    }

    fn cancel_flag_for(&self, agent_id: &str) -> Arc<AtomicBool> {
        let mut g = self.cancel_flags.lock().unwrap();
        g.entry(agent_id.to_owned())
            .or_insert_with(|| Arc::new(AtomicBool::new(false)))
            .clone()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_agent_turn(
        self: &Arc<Self>,
        agent_id: String,
        conversation_id: String,
        thread_id: String,
        user_text: String,
        skill_tags: Vec<String>,
        context_refs: Vec<ContextRef>,
        queue_item_id: Option<String>,
    ) {
        let engine = self.clone();
        tokio::spawn(async move {
            let _ = engine
                .execute_agent_turn(
                    &agent_id,
                    &conversation_id,
                    &thread_id,
                    &user_text,
                    skill_tags,
                    context_refs,
                    queue_item_id,
                )
                .await;
        });
    }

    /// Counts for the Usage page. Work goes on when it cannot be counted.
    pub(crate) fn count_request(&self, agent: &AgentProfile) {
        if let Err(error) = self.storage.record_request(agent, now_ms()) {
            tracing::warn!("a request was not counted: {error}");
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn execute_agent_turn(
        &self,
        agent_id: &str,
        conversation_id: &str,
        thread_id: &str,
        user_text: &str,
        skill_tags: Vec<String>,
        context_refs: Vec<ContextRef>,
        queue_item_id: Option<String>,
    ) -> Result<TurnOutcome, CoreError> {
        let Some(agent) = self.storage.get_agent(agent_id)? else {
            return Err(CoreError::not_found("agent", agent_id, "Agent not found."));
        };
        let cancel_flag = self.cancel_flag_for(agent_id);
        cancel_flag.store(false, Ordering::Relaxed);
        self.set_phase(agent_id, AgentPhase::Thinking);

        let input = TurnInput {
            agent: agent.clone(),
            conversation_id: conversation_id.to_owned(),
            thread_id: thread_id.to_owned(),
            user_text: user_text.to_owned(),
            skill_tags,
            context_refs,
            execution_context: None,
            cancel_flag,
        };

        let result = match agent.runtime_kind {
            AgentRuntimeKind::AcpCli => {
                self.count_request(&agent);
                AcpCliRuntime::new(self.live_tx.clone())
                    .run_turn(input)
                    .await
            }
            AgentRuntimeKind::Native => {
                let provider = self.resolve_provider(&agent.provider_id, &agent.model_id)?;
                let rt = NativeEngineRuntime::new(
                    self.storage.clone(),
                    provider,
                    Arc::new(LocalHashEmbedding::default()),
                    self.tools.clone(),
                    self.skills.clone(),
                    self.context.clone(),
                    self.live_tx.clone(),
                );
                self.count_request(&agent);
                rt.run_turn(input).await
            }
        };

        if let Some(qid) = queue_item_id {
            let status = if result.is_ok() {
                QueueItemStatus::Completed
            } else {
                QueueItemStatus::Failed
            };
            let _ = self.storage.set_queue_status(&qid, status);
            self.emit_event(DomainEvent::QueueUpdated {
                agent_id: agent_id.to_owned(),
            });
        }

        match result {
            Ok(outcome) => {
                match &outcome {
                    TurnOutcome::Reply { text, blocks, .. } => {
                        let msg = make_assistant_message(
                            conversation_id,
                            thread_id,
                            &agent,
                            text.clone(),
                            blocks.clone(),
                        );
                        let _ = self.storage.append_message(&msg);
                        self.set_phase(agent_id, AgentPhase::Idle);
                        self.emit_event(DomainEvent::MessagePosted {
                            conversation_id: conversation_id.to_owned(),
                            thread_id: thread_id.to_owned(),
                            message_id: msg.id,
                        });
                    }
                    TurnOutcome::AwaitingApproval {
                        request_id,
                        tool_name,
                        summary,
                        blocks,
                        ..
                    } => {
                        let msg = make_assistant_message(
                            conversation_id,
                            thread_id,
                            &agent,
                            summary.clone(),
                            blocks.clone(),
                        );
                        let _ = self.storage.append_message(&msg);
                        self.set_phase(agent_id, AgentPhase::WaitingApproval);
                        self.emit_event(DomainEvent::ApprovalRequested {
                            request_id: request_id.clone(),
                            agent_id: agent_id.to_owned(),
                            conversation_id: conversation_id.to_owned(),
                            tool_name: tool_name.clone(),
                        });
                        self.emit_event(DomainEvent::MessagePosted {
                            conversation_id: conversation_id.to_owned(),
                            thread_id: thread_id.to_owned(),
                            message_id: msg.id,
                        });
                    }
                    TurnOutcome::AwaitingAnswer {
                        request_id, blocks, ..
                    } => {
                        let msg = make_assistant_message(
                            conversation_id,
                            thread_id,
                            &agent,
                            "Waiting for your answer.".into(),
                            blocks.clone(),
                        );
                        let _ = self.storage.append_message(&msg);
                        self.set_phase(agent_id, AgentPhase::WaitingAnswer);
                        self.emit_event(DomainEvent::PromptRequested {
                            request_id: request_id.clone(),
                            agent_id: agent_id.to_owned(),
                            conversation_id: conversation_id.to_owned(),
                        });
                        self.emit_event(DomainEvent::MessagePosted {
                            conversation_id: conversation_id.to_owned(),
                            thread_id: thread_id.to_owned(),
                            message_id: msg.id,
                        });
                    }
                    TurnOutcome::HandOff {
                        target_agent_id,
                        task,
                    } => {
                        self.set_phase(agent_id, AgentPhase::Idle);
                        let note = make_assistant_message(
                            conversation_id,
                            thread_id,
                            &agent,
                            format!("Handed off to `{target_agent_id}`: {task}"),
                            vec![],
                        );
                        let _ = self.storage.append_message(&note);
                        self.emit_event(DomainEvent::MessagePosted {
                            conversation_id: conversation_id.to_owned(),
                            thread_id: thread_id.to_owned(),
                            message_id: note.id,
                        });
                    }
                    TurnOutcome::Cancelled => {
                        self.set_phase(agent_id, AgentPhase::Stopped);
                        let note = make_assistant_message(
                            conversation_id,
                            thread_id,
                            &agent,
                            "Stopped.".into(),
                            vec![ContentBlock::Stopped {
                                reason: "Stopped by user.".into(),
                                tasks: vec![agent.name.clone()],
                            }],
                        );
                        let _ = self.storage.append_message(&note);
                        self.emit_event(DomainEvent::MessagePosted {
                            conversation_id: conversation_id.to_owned(),
                            thread_id: thread_id.to_owned(),
                            message_id: note.id,
                        });
                    }
                }
                Ok(outcome)
            }
            Err(err) => {
                self.set_phase(agent_id, AgentPhase::Failed);
                let msg = make_assistant_message(
                    conversation_id,
                    thread_id,
                    &agent,
                    err.user_message().to_owned(),
                    vec![],
                );
                let _ = self.storage.append_message(&msg);
                self.emit_event(DomainEvent::MessagePosted {
                    conversation_id: conversation_id.to_owned(),
                    thread_id: thread_id.to_owned(),
                    message_id: msg.id,
                });
                Err(err)
            }
        }
    }

    fn acknowledge(&self, command_id: String) -> Result<CommandOutcome, CoreError> {
        Ok(CommandOutcome {
            command_id,
            committed_seq: self.storage.latest_seq()?,
            result: CommandResult::Ack,
        })
    }

    fn apply_task(
        &self,
        command_id: String,
        command: &Command,
    ) -> Result<CommandOutcome, CoreError> {
        let outcome = self
            .storage
            .apply_task_command(&command_id, command, now_ms())?;
        for event in outcome.events {
            self.publish_event(event);
        }
        Ok(CommandOutcome {
            command_id,
            committed_seq: outcome.committed_seq,
            result: outcome.result,
        })
    }

    pub async fn dispatch_command(
        self: &Arc<Self>,
        env: CommandEnvelope,
    ) -> Result<CommandOutcome, CoreError> {
        env.validate()?;
        let now = now_ms();
        match env.command {
            Command::CreateOrganization { name } => {
                let (organization, _, event) = self.storage.create_organization(&name, now)?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::Created {
                        id: organization.id,
                    },
                })
            }
            Command::CreateDepartment {
                organization_id,
                name,
                description,
            } => {
                let (department, event) =
                    self.storage
                        .create_department(&organization_id, &name, &description, now)?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::Created { id: department.id },
                })
            }
            Command::CreateProject {
                organization_id,
                department_id,
                name,
                description,
            } => {
                let (project, event) = self.storage.create_project(
                    &organization_id,
                    department_id.as_deref(),
                    &name,
                    &description,
                    now,
                )?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::Created { id: project.id },
                })
            }
            Command::StartProject { draft } => {
                let (project, event) = self
                    .start_project(&draft, projects::CLONE_PROTOCOLS)
                    .await?;
                let committed_seq = event.seq;
                self.publish_event(event);
                // The project is saved, so a problem here must not look like nothing was made.
                if let Err(error) = self.staff_project(&project) {
                    tracing::warn!("project crew not added: {}", error.user_message());
                }
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::Created { id: project.id },
                })
            }
            Command::SetProjectFolder { project_id, folder } => {
                let event = self.set_project_folder(&project_id, &folder)?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::Ack,
                })
            }
            Command::SetProjectContext {
                project_id,
                expected_revision,
                content,
            } => {
                let (context, event) = self.storage.update_project_context(
                    &project_id,
                    expected_revision,
                    &content,
                    now,
                )?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::Revision {
                        revision: context.revision,
                    },
                })
            }
            Command::AddDepartmentAgent {
                department_id,
                agent_id,
            } => {
                let (_, event) =
                    self.storage
                        .add_department_agent(&department_id, &agent_id, now)?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::Ack,
                })
            }
            Command::AddDepartmentMember {
                department_id,
                member_id,
                role,
            } => {
                let (_, event) =
                    self.storage
                        .add_department_member(&department_id, &member_id, &role, now)?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::Ack,
                })
            }
            Command::AddProjectAgent {
                project_id,
                agent_id,
                role,
            } => {
                let (_, event) =
                    self.storage
                        .add_project_agent(&project_id, &agent_id, &role, now)?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::Ack,
                })
            }
            Command::AddProjectMember {
                project_id,
                member_id,
                role,
            } => {
                let (_, event) =
                    self.storage
                        .add_project_member(&project_id, &member_id, &role, now)?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::Ack,
                })
            }
            Command::CreateArtifact {
                project_id,
                participant_id,
                participant_kind,
                title,
                kind,
                media_type,
                content,
                provenance,
                input_artifacts,
            } => {
                let (artifact, version, events) = self.storage.create_artifact_with_events(
                    nomibot_storage::NewArtifactInput {
                        project_id,
                        owner_id: participant_id,
                        owner_kind: participant_kind,
                        title,
                        kind,
                        version: nomibot_storage::ArtifactVersionInput {
                            media_type,
                            content,
                            provenance,
                            input_artifacts,
                            timestamp_ms: now,
                        },
                    },
                )?;
                let committed_seq = events.last().map(|event| event.seq).unwrap_or(0);
                for event in events {
                    self.publish_event(event);
                }
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::ArtifactCreated {
                        artifact_id: artifact.id,
                        version: version.version,
                    },
                })
            }
            Command::CreateArtifactVersion {
                artifact_id,
                participant_id,
                participant_kind,
                media_type,
                content,
                provenance,
                input_artifacts,
            } => {
                let (_, version, event) = self.storage.create_artifact_version_with_event(
                    &artifact_id,
                    &participant_id,
                    participant_kind,
                    nomibot_storage::ArtifactVersionInput {
                        media_type,
                        content,
                        provenance,
                        input_artifacts,
                        timestamp_ms: now,
                    },
                )?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::ArtifactVersionCreated {
                        artifact_id,
                        version: version.version,
                    },
                })
            }
            Command::GetArtifactContent {
                artifact_id,
                version,
                participant_id,
                participant_kind,
            } => {
                let metadata = self
                    .storage
                    .get_artifact_version(&artifact_id, version, &participant_id, participant_kind)?
                    .ok_or_else(|| {
                        CoreError::not_found(
                            "artifact version",
                            format!("{artifact_id}@{version}"),
                            "Artifact version not found.",
                        )
                    })?;
                let content = self.storage.read_artifact_version_content(
                    &artifact_id,
                    version,
                    &participant_id,
                    participant_kind,
                )?;
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: self.storage.latest_seq()?,
                    result: CommandResult::ArtifactContent {
                        artifact_id,
                        version,
                        media_type: metadata.media_type,
                        content,
                    },
                })
            }
            Command::ExportArtifact {
                artifact_id,
                version,
                participant_id,
                participant_kind,
                format,
            } => {
                let (export, content, event) = self.storage.export_artifact_version(
                    &artifact_id,
                    version,
                    &participant_id,
                    participant_kind,
                    format,
                    now,
                )?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::ArtifactExported { export, content },
                })
            }
            Command::RequestArtifactApproval {
                artifact_id,
                version,
                requester_id,
                requester_kind,
            } => {
                let (approval, event) = self.storage.request_artifact_approval_with_event(
                    &artifact_id,
                    version,
                    &requester_id,
                    requester_kind,
                    now,
                )?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::ArtifactApproval {
                        approval_id: approval.id,
                        status: approval.status,
                    },
                })
            }
            Command::ResolveArtifactApproval {
                approval_id,
                reviewer_id,
                reviewer_kind,
                decision,
                note,
            } => {
                let (approval, event) = self.storage.resolve_artifact_approval_with_event(
                    &approval_id,
                    &reviewer_id,
                    reviewer_kind,
                    decision,
                    note,
                    now,
                )?;
                let committed_seq = event.seq;
                self.publish_event(event);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq,
                    result: CommandResult::ArtifactApproval {
                        approval_id: approval.id,
                        status: approval.status,
                    },
                })
            }
            command @ (Command::CreateTask { .. }
            | Command::CreateSubtask { .. }
            | Command::DispatchReadySubtasks { .. }
            | Command::AssignTask { .. }
            | Command::SetTaskStatus { .. }
            | Command::AddTaskDependency { .. }
            | Command::UpdateTaskPlan { .. }
            | Command::CreateTaskPlan { .. }) => self.apply_task(env.command_id, &command),
            Command::StartTaskPlan { task_id } => {
                self.check_plan_can_run(&task_id)?;
                self.apply_task(env.command_id, &Command::StartTaskPlan { task_id })
            }
            Command::InstallReferenceOrganization { name } => {
                let id = self.install_reference_organization(&name)?;
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: self.storage.latest_seq()?,
                    result: CommandResult::Created { id },
                })
            }
            Command::DeleteOrganization {
                organization_id,
                remove_unused_crew,
            } => {
                self.delete_organization(&organization_id, remove_unused_crew)?;
                self.acknowledge(env.command_id)
            }
            Command::ResumeTaskPlan { task_id } => {
                self.check_plan_can_run(&task_id)?;
                self.forget_stop_requests(&task_id)?;
                self.apply_task(env.command_id, &Command::ResumeTaskPlan { task_id })
            }
            Command::ProposeWork {
                project_id,
                instruction,
            } => {
                let plan = self.assignment_plan(&project_id, &instruction)?;
                self.apply_task(
                    env.command_id,
                    &Command::CreateTaskPlan {
                        project_id,
                        plan,
                        start: false,
                    },
                )
            }
            Command::AssignWork {
                project_id,
                instruction,
            } => {
                let plan = self.assignment_plan(&project_id, &instruction)?;
                self.apply_task(
                    env.command_id,
                    &Command::CreateTaskPlan {
                        project_id,
                        plan,
                        start: true,
                    },
                )
            }
            Command::AskCrewMember {
                project_id,
                agent_id,
                instruction,
            } => {
                let plan = self.question_plan(&project_id, &agent_id, &instruction)?;
                self.apply_task(
                    env.command_id,
                    &Command::CreateTaskPlan {
                        project_id,
                        plan,
                        start: true,
                    },
                )
            }
            Command::StartStudioProduction {
                project_id,
                kind,
                title,
                brief,
            } => {
                let plan = self.studio_plan(&project_id, kind, &title, &brief)?;
                self.apply_task(
                    env.command_id,
                    &Command::CreateTaskPlan {
                        project_id,
                        plan,
                        start: true,
                    },
                )
            }
            Command::RequestArtifactRevision {
                artifact_id,
                participant_id,
                participant_kind,
                feedback,
            } => {
                let (project_id, plan) =
                    self.revision_plan(&artifact_id, &participant_id, participant_kind, &feedback)?;
                self.apply_task(
                    env.command_id,
                    &Command::CreateTaskPlan {
                        project_id,
                        plan,
                        start: true,
                    },
                )
            }
            Command::PublishCrew {
                project_id,
                slug,
                name,
                version,
                description,
                plan_task_ids,
                based_on,
            } => {
                let signed = self.publish_crew(packages::PublishRequest {
                    project_id,
                    slug,
                    name,
                    version,
                    description,
                    plan_task_ids,
                    based_on,
                })?;
                let payload = serde_json::to_value(signed)
                    .map_err(|_| CoreError::runtime("Could not write the package.", false))?;
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: self.storage.latest_seq()?,
                    result: CommandResult::ExportedJson { payload },
                })
            }
            Command::ImportCrewPackage { package } => {
                let id = self.import_crew(&package)?;
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: self.storage.latest_seq()?,
                    result: CommandResult::Created { id },
                })
            }
            Command::InstallCrewPackage { digest, project_id } => {
                self.install_crew_package(&digest, &project_id)?;
                self.acknowledge(env.command_id)
            }
            Command::SaveAutomation { automation } => {
                let id = self.storage.save_automation(&automation, now)?;
                let seq = self.emit_event(DomainEvent::AutomationsChanged {
                    project_id: automation.project_id,
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Created { id },
                })
            }
            Command::DeleteAutomation { automation_id } => {
                let project_id = self.storage.get_automation(&automation_id)?.project_id;
                self.storage.delete_automation(&automation_id)?;
                self.emit_event(DomainEvent::AutomationsChanged { project_id });
                self.acknowledge(env.command_id)
            }
            Command::RunAutomationNow { automation_id } => {
                let automation = self.storage.get_automation(&automation_id)?;
                let key = format!("manual:{}", env.command_id);
                let run = self.start_automation(&automation, &key)?;
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: self.storage.latest_seq()?,
                    result: run.map_or(CommandResult::Ack, |run| CommandResult::Created {
                        id: run.id,
                    }),
                })
            }
            Command::ResolveAutomationRun { run_id, approve } => {
                self.resolve_automation_run(&run_id, approve)?;
                self.acknowledge(env.command_id)
            }
            Command::ResolveWorkflowRun { run_id, approve } => {
                self.resolve_workflow_run(&run_id, approve).await?;
                self.acknowledge(env.command_id)
            }
            Command::StopWorkflowRun { run_id } => {
                self.stop_workflow_run(&run_id)?;
                self.acknowledge(env.command_id)
            }
            Command::InstallStudioCrew { project_id } => {
                self.install_studio_crew(&project_id)?;
                self.acknowledge(env.command_id)
            }
            Command::UpdateStudioSettings { settings } => {
                self.save_studio_settings(&settings)?;
                self.emit_event(DomainEvent::PluginsChanged {
                    area: "studio".into(),
                });
                self.acknowledge(env.command_id)
            }
            Command::CreateAgent { draft } => {
                let id = uuid::Uuid::new_v4().to_string();
                let ws = draft
                    .workspace_dir
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.config.data_dir.join("workspaces").join(&id));
                let _ = std::fs::create_dir_all(&ws);
                let profile = AgentProfile {
                    id: id.clone(),
                    name: draft.name,
                    title: draft.title,
                    avatar_seed: if draft.avatar_seed.is_empty() {
                        id.clone()
                    } else {
                        draft.avatar_seed
                    },
                    accent_color: if draft.accent_color.is_empty() {
                        "#4F46E5".into()
                    } else {
                        draft.accent_color
                    },
                    system_soul: draft.system_soul,
                    base_soul_id: draft.base_soul_id,
                    workspace_dir: ws.to_string_lossy().to_string(),
                    runtime_kind: draft.runtime_kind,
                    acp_flavor: draft.acp_flavor,
                    acp_command: draft.acp_command,
                    provider_id: draft.provider_id.unwrap_or_else(|| "ollama".into()),
                    model_id: draft.model_id.unwrap_or_else(|| "llama3.2".into()),
                    permission_level: draft.permission_level,
                    pinned: false,
                    hidden: false,
                    uses_memory: draft.uses_memory,
                    max_tool_turns: 12,
                    enabled_tools: draft.enabled_tools,
                    enabled_mcp_servers: draft.enabled_mcp_servers,
                    created_at_ms: now,
                    updated_at_ms: now,
                };
                self.storage.upsert_agent(&profile)?;
                self.storage.ensure_main_thread(&id)?;
                let seq = self.emit_event(DomainEvent::AgentCreated {
                    agent_id: id.clone(),
                    name: profile.name,
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Created { id },
                })
            }
            Command::CreateCrewMember { draft } => {
                let id = self.create_crew_member(draft).await?;
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: self.storage.latest_seq()?,
                    result: CommandResult::Created { id },
                })
            }
            Command::UpdateAgent { agent_id, patch } => {
                let Some(mut agent) = self.storage.get_agent(&agent_id)? else {
                    return Err(CoreError::not_found("agent", agent_id, "Agent not found."));
                };
                if let Some(v) = patch.name {
                    agent.name = v;
                }
                if let Some(v) = patch.title {
                    agent.title = v;
                }
                if let Some(v) = patch.accent_color {
                    agent.accent_color = v;
                }
                if let Some(v) = patch.system_soul {
                    agent.system_soul = v;
                }
                if let Some(v) = patch.runtime_kind {
                    agent.runtime_kind = v;
                }
                if let Some(v) = patch.acp_flavor {
                    agent.acp_flavor = Some(v);
                }
                if let Some(v) = patch.acp_command {
                    agent.acp_command = Some(v);
                }
                if let Some(v) = patch.provider_id {
                    agent.provider_id = v;
                }
                if let Some(v) = patch.model_id {
                    agent.model_id = v;
                }
                if let Some(v) = patch.permission_level {
                    agent.permission_level = v;
                }
                if let Some(v) = patch.pinned {
                    agent.pinned = v;
                }
                if let Some(v) = patch.hidden {
                    agent.hidden = v;
                }
                if let Some(v) = patch.uses_memory {
                    agent.uses_memory = v;
                }
                if let Some(v) = patch.max_tool_turns {
                    agent.max_tool_turns = v;
                }
                if let Some(v) = patch.enabled_tools {
                    agent.enabled_tools = v;
                }
                if let Some(v) = patch.enabled_mcp_servers {
                    agent.enabled_mcp_servers = v;
                }
                agent.updated_at_ms = now;
                self.storage.upsert_agent(&agent)?;
                let seq = self.emit_event(DomainEvent::AgentUpdated { agent_id });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::DeleteAgent { agent_id } => {
                self.storage.delete_agent(&agent_id)?;
                let seq = self.emit_event(DomainEvent::AgentDeleted { agent_id });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::ExportAgentTemplate { agent_id } => {
                let Some(agent) = self.storage.get_agent(&agent_id)? else {
                    return Err(CoreError::not_found("agent", agent_id, "Agent not found."));
                };
                if contains_probable_secret(&agent.system_soul) {
                    return Err(CoreError::validation(
                        Some("system_soul"),
                        "Remove secrets from SOUL before exporting.",
                    ));
                }
                let tpl = AgentTemplate {
                    id: agent.id,
                    name: agent.name,
                    title: agent.title,
                    avatar_seed: agent.avatar_seed,
                    accent_color: agent.accent_color,
                    system_soul: agent.system_soul,
                    skills: vec![],
                    routine_names: vec![],
                };
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: self.storage.latest_seq().unwrap_or(0),
                    result: CommandResult::ExportedJson {
                        payload: serde_json::to_value(tpl).unwrap_or(Value::Null),
                    },
                })
            }
            Command::ImportAgentTemplate { template_json } => {
                let tpl: AgentTemplate = serde_json::from_str(&template_json).map_err(|e| {
                    CoreError::validation(
                        Some("template_json"),
                        format!("Invalid template JSON: {e}"),
                    )
                })?;
                let id = uuid::Uuid::new_v4().to_string();
                let ws = self.config.data_dir.join("workspaces").join(&id);
                let _ = std::fs::create_dir_all(&ws);
                self.storage.upsert_agent(&AgentProfile {
                    id: id.clone(),
                    name: tpl.name.clone(),
                    title: tpl.title,
                    avatar_seed: tpl.avatar_seed,
                    accent_color: tpl.accent_color,
                    system_soul: tpl.system_soul,
                    base_soul_id: None,
                    workspace_dir: ws.to_string_lossy().to_string(),
                    runtime_kind: AgentRuntimeKind::Native,
                    acp_flavor: None,
                    acp_command: None,
                    provider_id: "ollama".into(),
                    model_id: "llama3.2".into(),
                    permission_level: PermissionLevel::Confined,
                    pinned: false,
                    hidden: false,
                    uses_memory: true,
                    max_tool_turns: 12,
                    enabled_tools: vec![],
                    enabled_mcp_servers: vec![],
                    created_at_ms: now,
                    updated_at_ms: now,
                })?;
                self.storage.ensure_main_thread(&id)?;
                for sk in tpl.skills {
                    let _ = self.skills.install_local_skill(
                        &sk.slug,
                        &sk.skill_md,
                        &sk.references,
                        Some(&id),
                    );
                }
                let seq = self.emit_event(DomainEvent::AgentCreated {
                    agent_id: id.clone(),
                    name: tpl.name,
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Created { id },
                })
            }
            Command::SendMessage {
                target,
                text,
                mut skill_tags,
                context_refs,
                ..
            } => {
                for tag in extract_skill_tags(&text) {
                    if !skill_tags.contains(&tag) {
                        skill_tags.push(tag);
                    }
                }
                let (agent_id, conv_id, thread_id) = match target {
                    ConversationTarget::Agent {
                        agent_id,
                        thread_id,
                    } => {
                        let tid = match thread_id {
                            Some(t) => t,
                            None => self.storage.ensure_main_thread(&agent_id)?,
                        };
                        (agent_id.clone(), agent_id, tid)
                    }
                    ConversationTarget::Channel { channel_id } => {
                        let ch = self
                            .storage
                            .list_channels()?
                            .into_iter()
                            .find(|c| c.id == channel_id)
                            .ok_or_else(|| {
                                CoreError::not_found("channel", &channel_id, "Channel not found.")
                            })?;
                        let owner = ch
                            .owner_agent_id
                            .or_else(|| ch.member_agent_ids.first().cloned())
                            .unwrap_or_else(|| "atlas".into());
                        (owner, channel_id.clone(), format!("ch-{channel_id}"))
                    }
                };
                let msg = MessageView {
                    id: uuid::Uuid::new_v4().to_string(),
                    conversation_id: conv_id.clone(),
                    thread_id: thread_id.clone(),
                    role: MessageRole::User,
                    sender_name: "You".into(),
                    sender_agent_id: None,
                    text: text.clone(),
                    blocks: vec![],
                    created_at_ms: now,
                };
                self.storage.append_message(&msg)?;
                self.watcher
                    .observe_user_message(&agent_id, &thread_id, &text);
                let q = self.storage.enqueue_item(
                    &agent_id,
                    &conv_id,
                    &thread_id,
                    "user",
                    &text.chars().take(80).collect::<String>(),
                    &json!({"text": text}).to_string(),
                )?;
                let seq = self.emit_event(DomainEvent::MessagePosted {
                    conversation_id: conv_id.clone(),
                    thread_id: thread_id.clone(),
                    message_id: msg.id.clone(),
                });
                self.emit_event(DomainEvent::QueueUpdated {
                    agent_id: agent_id.clone(),
                });
                self.spawn_agent_turn(
                    agent_id,
                    conv_id,
                    thread_id.clone(),
                    text,
                    skill_tags,
                    context_refs,
                    Some(q.id.clone()),
                );
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::MessageQueued {
                        message_id: msg.id,
                        queue_item_id: q.id,
                        thread_id,
                    },
                })
            }
            Command::CreateThread { agent_id, title } => {
                let id = self.storage.create_thread(&agent_id, &title, None, None)?;
                let seq = self.emit_event(DomainEvent::AgentUpdated { agent_id });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Created { id },
                })
            }
            Command::BranchThread {
                agent_id,
                from_message_id,
                title,
            } => {
                let t = title.unwrap_or_else(|| "Side thread".into());
                let id = self
                    .storage
                    .create_thread(&agent_id, &t, None, Some(&from_message_id))?;
                let seq = self.emit_event(DomainEvent::AgentUpdated { agent_id });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Created { id },
                })
            }
            Command::QueueControl {
                agent_id,
                item_id,
                action,
            } => {
                match action {
                    QueueAction::Pause => self.storage.pause_or_resume_queue(&agent_id, true)?,
                    QueueAction::Resume => self.storage.pause_or_resume_queue(&agent_id, false)?,
                    QueueAction::CancelItem => {
                        if let Some(id) = item_id {
                            self.storage
                                .set_queue_status(&id, QueueItemStatus::Cancelled)?;
                        }
                    }
                    QueueAction::ClearAll => self.storage.clear_queue(&agent_id)?,
                    QueueAction::MoveUp | QueueAction::MoveDown => {}
                }
                let seq = self.emit_event(DomainEvent::QueueUpdated { agent_id });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::StopAgent { scope } => {
                match scope {
                    StopScope::Agent { agent_id } => {
                        self.cancel_agent_turn(&agent_id);
                        self.set_phase(&agent_id, AgentPhase::Stopped);
                    }
                    StopScope::ThisChat { conversation_id } => {
                        self.cancel_flag_for(&conversation_id)
                            .store(true, Ordering::Relaxed);
                        self.set_phase(&conversation_id, AgentPhase::Stopped);
                    }
                    StopScope::Everything => {
                        if let Ok(g) = self.cancel_flags.lock() {
                            for flag in g.values() {
                                flag.store(true, Ordering::Relaxed);
                            }
                        }
                        if let Ok(mut p) = self.phases.lock() {
                            for v in p.values_mut() {
                                *v = AgentPhase::Stopped;
                            }
                        }
                    }
                }
                let seq = self.emit_event(DomainEvent::ResyncRequired {
                    reason: "Agent stopped.".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::ResolveApproval {
                request_id,
                decision,
            } => {
                let Some((agent_id, _tool, execution_attempt_id)) =
                    self.storage.resolve_approval(&request_id, decision)?
                else {
                    return Err(CoreError::not_found(
                        "approval",
                        request_id,
                        "Approval already resolved or expired.",
                    ));
                };
                if let Some(attempt_id) = execution_attempt_id {
                    let operation = self.storage.resume_execution_after_approval(
                        &format!("{}-approval-resume", env.command_id),
                        &attempt_id,
                        &request_id,
                        decision,
                        now_ms(),
                    )?;
                    self.publish_execution_operation(operation);
                }
                let new_status = if decision == ApprovalDecision::Decline {
                    ApprovalStatus::Declined
                } else {
                    ApprovalStatus::Accepted
                };
                let _ = self
                    .storage
                    .update_approval_status_in_messages(&request_id, new_status);
                self.set_phase(&agent_id, AgentPhase::Idle);
                let seq = self.emit_event(DomainEvent::ApprovalResolved {
                    request_id,
                    decision: format!("{decision:?}").to_lowercase(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::AnswerPrompt {
                request_id,
                answers,
            } => {
                let seq = self.emit_event(DomainEvent::ApprovalResolved {
                    request_id,
                    decision: serde_json::to_string(&answers).unwrap_or_default(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::CompactContext {
                agent_id,
                thread_id,
            } => {
                let tid = thread_id.unwrap_or_else(|| format!("main-{agent_id}"));
                let seq = self.emit_event(DomainEvent::ContextCompacted {
                    agent_id,
                    thread_id: tid,
                    before_tokens: 0,
                    after_tokens: 0,
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Compacted {
                        before_tokens: 0,
                        after_tokens: 0,
                    },
                })
            }
            Command::CreateChannel {
                name,
                topic,
                member_agent_ids,
            } => {
                let id = uuid::Uuid::new_v4().to_string();
                let owner = member_agent_ids.first().cloned();
                self.storage.upsert_channel(&ChannelView {
                    id: id.clone(),
                    name,
                    topic,
                    owner_agent_id: owner,
                    member_agent_ids,
                    archived: false,
                    created_at_ms: now,
                    updated_at_ms: now,
                })?;
                let seq = self.emit_event(DomainEvent::ChannelUpdated {
                    channel_id: id.clone(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Created { id },
                })
            }
            Command::UpdateChannel {
                channel_id,
                name,
                topic,
                member_agent_ids,
                archived,
            } => {
                let mut ch = self
                    .storage
                    .list_channels()?
                    .into_iter()
                    .find(|c| c.id == channel_id)
                    .ok_or_else(|| {
                        CoreError::not_found("channel", &channel_id, "Channel not found.")
                    })?;
                if let Some(v) = name {
                    ch.name = v;
                }
                if let Some(v) = topic {
                    ch.topic = v;
                }
                if let Some(v) = member_agent_ids {
                    ch.member_agent_ids = v;
                }
                if let Some(v) = archived {
                    ch.archived = v;
                }
                ch.updated_at_ms = now;
                self.storage.upsert_channel(&ch)?;
                let seq = self.emit_event(DomainEvent::ChannelUpdated { channel_id });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::ReassignChannelOwner {
                channel_id,
                agent_id,
            } => {
                let mut ch = self
                    .storage
                    .list_channels()?
                    .into_iter()
                    .find(|c| c.id == channel_id)
                    .ok_or_else(|| {
                        CoreError::not_found("channel", &channel_id, "Channel not found.")
                    })?;
                ch.owner_agent_id = Some(agent_id);
                ch.updated_at_ms = now;
                self.storage.upsert_channel(&ch)?;
                let seq = self.emit_event(DomainEvent::ChannelUpdated { channel_id });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::UpdateScoutConfig { patch } => {
                let mut cfg = self.storage.load_scout_config()?;
                if let Some(v) = patch.enabled {
                    cfg.enabled = v;
                }
                if let Some(v) = patch.topic_deadlines {
                    cfg.topic_deadlines = v;
                }
                if let Some(v) = patch.topic_replies {
                    cfg.topic_replies = v;
                }
                if let Some(v) = patch.topic_next_steps {
                    cfg.topic_next_steps = v;
                }
                if let Some(v) = patch.topic_ideas {
                    cfg.topic_ideas = v;
                }
                if let Some(v) = patch.alert_window_start_hour {
                    cfg.alert_window_start_hour = v;
                }
                if let Some(v) = patch.alert_window_end_hour {
                    cfg.alert_window_end_hour = v;
                }
                if let Some(v) = patch.daily_review_cap {
                    cfg.daily_review_cap = v;
                }
                if let Some(v) = patch.skill_learning_enabled {
                    cfg.skill_learning_enabled = v;
                }
                if let Some(v) = patch.notify_enabled {
                    cfg.notify_enabled = v;
                }
                self.storage.save_scout_config(&cfg)?;
                let seq = self.emit_event(DomainEvent::ScoutConfigUpdated);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::ActOnFollowUp { item_id, action } => {
                self.watcher.act(&item_id, action)?;
                let seq = self.emit_event(DomainEvent::FollowUpChanged { item_id });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::UpsertRoutine { routine } => {
                self.storage.upsert_routine(&routine)?;
                let seq = self.emit_event(DomainEvent::RoutineUpdated {
                    routine_id: routine.id,
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::DeleteRoutine { routine_id } => {
                self.storage.delete_routine(&routine_id)?;
                let seq = self.emit_event(DomainEvent::RoutineUpdated { routine_id });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::RunRoutineNow {
                routine_id,
                payload,
            } => {
                let routine = self
                    .storage
                    .list_routines()?
                    .into_iter()
                    .find(|r| r.id == routine_id)
                    .ok_or_else(|| {
                        CoreError::not_found("routine", &routine_id, "Routine not found.")
                    })?;
                let run = run_routine(
                    &self.storage,
                    &SystemClock,
                    self.as_ref(),
                    &routine,
                    payload.as_deref(),
                )
                .await?;
                let seq = self.emit_event(DomainEvent::RoutineRunFinished {
                    run_id: run.id.clone(),
                    routine_id,
                    status: run.status,
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::RoutineTriggered { run_id: run.id },
                })
            }
            Command::SaveWorkflow {
                graph,
                expected_revision,
            } => {
                let saved = self.storage.save_workflow(&graph, expected_revision)?;
                let seq = self.emit_event(DomainEvent::WorkflowUpdated {
                    workflow_id: saved.id.clone(),
                    revision: saved.revision,
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Created { id: saved.id },
                })
            }
            Command::DeleteWorkflow { workflow_id } => {
                self.storage.delete_workflow(&workflow_id)?;
                let seq = self.emit_event(DomainEvent::WorkflowUpdated {
                    workflow_id,
                    revision: 0,
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::RunWorkflow { workflow_id, input } => {
                let (run_id, seq) = self.run_saved_workflow(&workflow_id, input).await?;
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::WorkflowStarted { run_id },
                })
            }
            Command::UpsertProvider { provider } => {
                let mut stored = provider;
                if let Some(secret_value) = stored
                    .api_key_inline
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    let reference = stored
                        .api_key_secret
                        .clone()
                        .unwrap_or_else(|| format!("provider:{}", stored.id));
                    self.secrets.write(&reference, secret_value);
                    if self.secrets.read(&reference).as_deref() != Some(secret_value) {
                        return Err(CoreError::runtime(
                            "The configured secret store did not retain the provider credential.",
                            false,
                        ));
                    }
                    stored.api_key_secret = Some(reference);
                }
                stored.api_key_inline = None;
                self.storage.upsert_provider(&stored)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "providers".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::DeleteProvider { provider_id } => {
                self.storage.delete_provider(&provider_id)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "providers".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::UpsertMcpServer { config } => {
                let mut saved = config.clone();
                if let Ok(count) = sync_mcp_server_tools(
                    &self.tools,
                    config,
                    self.http.clone(),
                    self.secrets.clone(),
                )
                .await
                {
                    saved.discovered_tools = count;
                }
                self.storage.upsert_mcp_server(&saved)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged { area: "mcp".into() });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::DeleteMcpServer { server_id } => {
                self.tools.clear_by_source(&format!("mcp:{server_id}"));
                self.storage.delete_mcp_server(&server_id)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged { area: "mcp".into() });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::UpsertCustomTool { manifest } => {
                register_custom_tool(
                    &self.tools,
                    manifest.clone(),
                    self.http.clone(),
                    self.secrets.clone(),
                )?;
                self.storage.upsert_custom_tool(&manifest)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "tools".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Created { id: manifest.id },
                })
            }
            Command::DeleteCustomTool { tool_id } => {
                let tools = self.storage.list_custom_tools()?;
                if let Some(t) = tools.iter().find(|x| x.id == tool_id) {
                    self.tools.unregister(&t.name);
                }
                self.storage.delete_custom_tool(&tool_id)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "tools".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::InstallSkill {
                slug,
                skill_md,
                references,
                agent_id,
            } => {
                self.skills.install_local_skill(
                    &slug,
                    &skill_md,
                    &references,
                    agent_id.as_deref(),
                )?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "skills".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::ToggleSkill {
                slug,
                agent_id,
                enabled,
            } => {
                self.storage
                    .toggle_skill(&slug, agent_id.as_deref(), enabled)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "skills".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::DeleteSkill { slug, agent_id } => {
                self.storage.delete_skill(&slug, agent_id.as_deref())?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "skills".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::InstallPluginBundle { bundle, .. } => {
                install_plugin_bundle(
                    &self.storage,
                    &self.tools,
                    &self.skills,
                    self.http.clone(),
                    self.secrets.clone(),
                    bundle,
                )
                .await?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "bundles".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::UninstallPluginBundle { slug } => {
                uninstall_plugin_bundle(&self.storage, &self.tools, &slug)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "bundles".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::UpsertMcpServerGrant { mut grant } => {
                if grant.token_hash.is_none() {
                    let raw = format!("nbm_{}", uuid::Uuid::new_v4().simple());
                    grant.token_hash = Some(hash_token(&raw));
                    self.storage.upsert_mcp_grant(&grant)?;
                    let seq = self.emit_event(DomainEvent::PluginsChanged {
                        area: "mcp_grants".into(),
                    });
                    return Ok(CommandOutcome {
                        command_id: env.command_id,
                        committed_seq: seq,
                        result: CommandResult::ExportedJson {
                            payload: json!({"grant_id": grant.id, "token": raw}),
                        },
                    });
                }
                self.storage.upsert_mcp_grant(&grant)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "mcp_grants".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::RevokeMcpServerGrant { grant_id } => {
                self.storage.revoke_mcp_grant(&grant_id)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "mcp_grants".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::UpsertMemory { draft } => {
                let id = draft.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                let item = MemoryItem {
                    id: id.clone(),
                    content: draft.content,
                    kind: draft.kind,
                    scope: draft.scope,
                    scope_id: draft.scope_id,
                    weight: 1.0,
                    pinned: draft.pinned,
                    archived: false,
                    created_at_ms: now,
                    last_used_at_ms: None,
                };
                self.storage.upsert_memory(&item, None)?;
                let seq = self.emit_event(DomainEvent::MemoryChanged);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Created { id },
                })
            }
            Command::DeleteMemory { memory_id } => {
                self.storage.delete_memory(&memory_id)?;
                let seq = self.emit_event(DomainEvent::MemoryChanged);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::ConfigureMemoryBackend { config } => {
                self.storage.save_memory_backend_config(&config)?;
                let seq = self.emit_event(DomainEvent::MemoryChanged);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::ConfigureContextProvider {
                provider_id,
                enabled,
                priority,
                token_budget,
                config,
            } => {
                let mut existing = self.context.list_views(&self.storage);
                let mut cp = existing.drain(..).find(|v| v.id == provider_id).unwrap_or(
                    ContextProviderView {
                        id: provider_id.clone(),
                        name: provider_id,
                        description: String::new(),
                        enabled,
                        priority: 50,
                        token_budget: 800,
                        config: json!({}),
                    },
                );
                cp.enabled = enabled;
                if let Some(p) = priority {
                    cp.priority = p;
                }
                if let Some(b) = token_budget {
                    cp.token_budget = b;
                }
                if let Some(c) = config {
                    cp.config = c;
                }
                self.storage.upsert_context_provider(&cp)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "context".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::GeneratePairingToken { label } => {
                let code = format!(
                    "{:04}-{:04}",
                    fastrand::u16(1000..9999),
                    fastrand::u16(1000..9999)
                );
                let expires_at_ms = now + 10 * 60_000;
                self.storage
                    .create_pairing_code(&code, label.as_deref(), expires_at_ms)?;
                if let Ok(mut g) = self.active_pairing.lock() {
                    *g = Some((code.clone(), expires_at_ms));
                }
                let seq = self.emit_event(DomainEvent::PairingChanged);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::PairingCode {
                        code,
                        expires_at_ms,
                    },
                })
            }
            Command::RevokePairedDevice { device_id } => {
                self.storage.revoke_paired_device(&device_id)?;
                let seq = self.emit_event(DomainEvent::PairingChanged);
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
            Command::QueryAgentTable { agent_id, sql } => {
                let (columns, rows, truncated) =
                    AgentTableSandbox::query_read_only(self.storage.data_dir(), &agent_id, &sql)?;
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: self.storage.latest_seq().unwrap_or(0),
                    result: CommandResult::TableQuery {
                        columns,
                        rows,
                        truncated,
                    },
                })
            }
            Command::AcceptSkillSuggestion { slug, skill_md, .. } => {
                self.skills
                    .install_local_skill(&slug, &skill_md, &[], None)?;
                let seq = self.emit_event(DomainEvent::PluginsChanged {
                    area: "skills".into(),
                });
                Ok(CommandOutcome {
                    command_id: env.command_id,
                    committed_seq: seq,
                    result: CommandResult::Ack,
                })
            }
        }
    }

    pub fn query_snapshot(&self, query: SnapshotQuery) -> Result<SnapshotResponse, CoreError> {
        let as_of_seq = self.storage.latest_seq().unwrap_or(0);
        let captured_at_ms = now_ms();
        let data = match query {
            SnapshotQuery::OrganizationList => {
                SnapshotData::OrganizationList(OrganizationListSnapshot {
                    organizations: self.storage.list_organizations()?,
                })
            }
            SnapshotQuery::DepartmentList { organization_id } => {
                SnapshotData::DepartmentList(DepartmentListSnapshot {
                    departments: self.storage.list_departments(&organization_id)?,
                })
            }
            SnapshotQuery::DepartmentDetail { department_id } => {
                let department = self
                    .storage
                    .get_department(&department_id)?
                    .ok_or_else(|| {
                        CoreError::not_found("department", &department_id, "Department not found.")
                    })?;
                SnapshotData::DepartmentDetail(DepartmentDetailSnapshot {
                    participants: self.storage.list_department_participants(&department_id)?,
                    department,
                })
            }
            SnapshotQuery::ProjectList { organization_id } => {
                SnapshotData::ProjectList(ProjectListSnapshot {
                    projects: self.storage.list_projects(&organization_id)?,
                })
            }
            SnapshotQuery::ProjectDetail { project_id } => {
                let project = self.storage.get_project(&project_id)?.ok_or_else(|| {
                    CoreError::not_found("project", &project_id, "Project not found.")
                })?;
                SnapshotData::ProjectDetail(ProjectDetailSnapshot {
                    context: self.storage.get_project_context(&project_id)?,
                    participants: self.storage.list_project_participants(&project_id)?,
                    project,
                })
            }
            SnapshotQuery::ProjectArtifacts {
                project_id,
                participant_id,
                participant_kind,
            } => SnapshotData::ProjectArtifacts(ArtifactListSnapshot {
                artifacts: self.storage.list_project_artifacts(
                    &project_id,
                    &participant_id,
                    participant_kind,
                )?,
            }),
            SnapshotQuery::ArtifactDetail {
                artifact_id,
                participant_id,
                participant_kind,
            } => {
                let artifact = self
                    .storage
                    .get_artifact(&artifact_id, &participant_id, participant_kind)?
                    .ok_or_else(|| {
                        CoreError::not_found("artifact", &artifact_id, "Artifact not found.")
                    })?;
                let approvals = self.storage.list_artifact_approvals(
                    &artifact_id,
                    &participant_id,
                    participant_kind,
                )?;
                SnapshotData::ArtifactDetail(ArtifactDetailSnapshot {
                    artifact,
                    approvals,
                })
            }
            SnapshotQuery::ArtifactVersion {
                artifact_id,
                version,
                participant_id,
                participant_kind,
            } => {
                let version = self
                    .storage
                    .get_artifact_version(&artifact_id, version, &participant_id, participant_kind)?
                    .ok_or_else(|| {
                        CoreError::not_found(
                            "artifact version",
                            format!("{artifact_id}@{version}"),
                            "Artifact version not found.",
                        )
                    })?;
                SnapshotData::ArtifactVersion(ArtifactVersionSnapshot { version })
            }
            SnapshotQuery::ArtifactPreview {
                artifact_id,
                version,
                participant_id,
                participant_kind,
            } => SnapshotData::ArtifactPreview(self.storage.preview_artifact_version(
                &artifact_id,
                version,
                &participant_id,
                participant_kind,
            )?),
            SnapshotQuery::ArtifactExports {
                artifact_id,
                participant_id,
                participant_kind,
            } => SnapshotData::ArtifactExports(ArtifactExportListSnapshot {
                exports: self.storage.list_artifact_exports(
                    &artifact_id,
                    &participant_id,
                    participant_kind,
                )?,
            }),
            SnapshotQuery::ArtifactApprovals {
                artifact_id,
                participant_id,
                participant_kind,
            } => SnapshotData::ArtifactApprovals(ArtifactApprovalListSnapshot {
                approvals: self.storage.list_artifact_approvals(
                    &artifact_id,
                    &participant_id,
                    participant_kind,
                )?,
            }),
            SnapshotQuery::ProjectAutomations { project_id } => {
                SnapshotData::ProjectAutomations(ProjectAutomationsSnapshot {
                    automations: self.storage.list_automations(Some(&project_id))?,
                    runs: self.storage.list_automation_runs(&project_id, 50)?,
                })
            }
            SnapshotQuery::OrganizationOverview { organization_id } => {
                SnapshotData::OrganizationOverview(self.organization_overview(&organization_id)?)
            }
            SnapshotQuery::PlanDetail { task_id } => {
                SnapshotData::PlanDetail(self.plan_detail(&task_id)?)
            }
            SnapshotQuery::ProjectFiles { project_id } => {
                SnapshotData::ProjectFiles(self.project_files(&project_id)?)
            }
            SnapshotQuery::ProjectFile { project_id, path } => {
                SnapshotData::ProjectFile(self.project_file(&project_id, &path)?)
            }
            SnapshotQuery::CrewCatalog { search } => {
                SnapshotData::CrewCatalog(self.crew_catalog(search.as_deref())?)
            }
            SnapshotQuery::CrewPackageFile { package } => {
                SnapshotData::CrewPackagePreview(self.preview_crew(&package)?)
            }
            SnapshotQuery::CrewPackageDetail { digest } => {
                SnapshotData::CrewPackagePreview(self.saved_crew_preview(&digest)?)
            }
            SnapshotQuery::StudioStatus => SnapshotData::StudioStatus(self.studio_status()?),
            SnapshotQuery::ProjectTasks { project_id } => {
                SnapshotData::ProjectTasks(TaskListSnapshot {
                    tasks: self.storage.list_tasks(&project_id)?,
                })
            }
            SnapshotQuery::TaskDetail { task_id } => {
                let task = self
                    .storage
                    .get_task(&task_id)?
                    .ok_or_else(|| CoreError::not_found("task", &task_id, "Task not found."))?;
                SnapshotData::TaskDetail(TaskDetailSnapshot {
                    dependencies: self.storage.list_task_dependencies(&task_id)?,
                    dependents: self.storage.list_task_dependents(&task_id)?,
                    children: self.storage.list_task_children(&task_id)?,
                    task,
                })
            }
            SnapshotQuery::TaskExecutionHistory { task_id } => {
                let attempts = self
                    .storage
                    .list_execution_attempts(&task_id)?
                    .into_iter()
                    .map(ExecutionAttemptView::from)
                    .collect();
                SnapshotData::TaskExecutionHistory(TaskExecutionHistorySnapshot {
                    task_id,
                    attempts,
                })
            }
            SnapshotQuery::ExecutionAttemptDetail { attempt_id, limit } => {
                let attempt = self
                    .storage
                    .get_execution_attempt(&attempt_id)?
                    .ok_or_else(|| {
                        CoreError::not_found(
                            "execution_attempt",
                            &attempt_id,
                            "Execution attempt not found.",
                        )
                    })?;
                let events = self.storage.execution_events_for_attempt(
                    &attempt_id,
                    limit.unwrap_or(100).clamp(1, 500),
                )?;
                SnapshotData::ExecutionAttemptDetail(ExecutionAttemptDetailSnapshot {
                    attempt: ExecutionAttemptView::from(attempt),
                    events,
                })
            }
            SnapshotQuery::WorkspaceOverview => {
                let agents = self.agent_summaries()?;
                let channels = self.storage.list_channels()?;
                let scout = self.watcher.build_dashboard()?;
                SnapshotData::WorkspaceOverview(WorkspaceOverviewSnapshot {
                    host_name: self.config.host_name.clone(),
                    pending_approvals_total: self
                        .storage
                        .count_pending_approvals(None)
                        .unwrap_or(0),
                    paired_devices_count: self
                        .storage
                        .list_paired_devices()
                        .map(|d| d.into_iter().filter(|x| !x.revoked).count() as u32)
                        .unwrap_or(0),
                    providers_configured: self
                        .storage
                        .list_providers()
                        .map(|p| p.len() as u32)
                        .unwrap_or(0),
                    mcp_servers_count: self
                        .storage
                        .list_mcp_servers()
                        .map(|m| m.len() as u32)
                        .unwrap_or(0),
                    skills_count: self.skills.list_skills(None, None).len() as u32,
                    custom_tools_count: self
                        .storage
                        .list_custom_tools()
                        .map(|t| t.len() as u32)
                        .unwrap_or(0),
                    scout_today_count: scout.today.len() as u32,
                    agents,
                    channels,
                })
            }
            SnapshotQuery::AgentList => SnapshotData::AgentList(AgentListSnapshot {
                agents: self.agent_summaries()?,
            }),
            SnapshotQuery::Conversation {
                conversation_id,
                thread_id,
                limit,
            } => {
                let is_channel = self
                    .storage
                    .list_channels()
                    .unwrap_or_default()
                    .iter()
                    .any(|c| c.id == conversation_id);
                let tid = match thread_id {
                    Some(t) => t,
                    None if is_channel => format!("ch-{conversation_id}"),
                    None => self
                        .storage
                        .ensure_main_thread(&conversation_id)
                        .unwrap_or_else(|_| format!("main-{conversation_id}")),
                };
                let threads = if is_channel {
                    vec![]
                } else {
                    self.storage
                        .list_threads(&conversation_id)
                        .unwrap_or_default()
                };
                let messages =
                    self.storage
                        .list_messages(&conversation_id, &tid, limit.unwrap_or(100))?;
                let queue = if is_channel {
                    vec![]
                } else {
                    self.storage
                        .list_queue(&conversation_id)
                        .unwrap_or_default()
                };
                let phase = self.get_phase(&conversation_id);
                SnapshotData::Conversation(ConversationSnapshot {
                    conversation_id,
                    thread_id: tid,
                    threads,
                    messages,
                    queue,
                    streaming_draft: None,
                    streaming_thinking: None,
                    context_budget: Some(ContextBudgetState::new(128_000)),
                    phase,
                })
            }
            SnapshotQuery::ChannelList => SnapshotData::ChannelList(ChannelListSnapshot {
                channels: self.storage.list_channels()?,
            }),
            SnapshotQuery::ScoutDashboard => {
                SnapshotData::ScoutDashboard(self.watcher.build_dashboard()?)
            }
            SnapshotQuery::WorkflowList => SnapshotData::WorkflowList(WorkflowListSnapshot {
                workflows: self.storage.list_workflows()?,
                recent_runs: self.storage.list_workflow_runs(25)?,
            }),
            SnapshotQuery::PluginsStudio => SnapshotData::PluginsStudio(PluginsStudioSnapshot {
                providers: self.storage.list_providers()?,
                custom_tools: self.storage.list_custom_tools()?,
                mcp_servers: self.storage.list_mcp_servers()?,
                mcp_grants: self.storage.list_mcp_grants()?,
                skills: self.skills.list_skills(None, None),
                context_providers: self.context.list_views(&self.storage),
                installed_plugins: self.storage.list_installed_plugins()?,
            }),
            SnapshotQuery::MemoryExplorer { query, scope_id } => {
                let backend = self.storage.load_memory_backend_config()?;
                let items =
                    self.storage
                        .list_memories(scope_id.as_deref(), query.as_deref(), 200)?;
                let total_count = items.len() as u32;
                SnapshotData::MemoryExplorer(MemoryExplorerSnapshot {
                    backend,
                    items,
                    total_count,
                })
            }
            SnapshotQuery::HostStatus => {
                let (code, exp) = self
                    .active_pairing
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .map(|(c, e)| (Some(c), Some(e)))
                    .unwrap_or((None, None));
                SnapshotData::HostStatus(HostStatusSnapshot {
                    host_id: self.config.host_id.clone(),
                    host_name: self.config.host_name.clone(),
                    listen_addr: self.config.listen_addr.clone(),
                    active_pairing_code: code,
                    pairing_expires_at_ms: exp,
                    paired_devices: self.storage.list_paired_devices()?,
                    uptime_secs: (captured_at_ms.saturating_sub(self.started_at_ms)) / 1000,
                    version: env!("CARGO_PKG_VERSION").into(),
                })
            }
        };
        Ok(SnapshotResponse {
            as_of_seq,
            captured_at_ms,
            data,
        })
    }

    fn agent_summaries(&self) -> Result<Vec<AgentStatusSummary>, CoreError> {
        let agents = self.storage.list_agents()?;
        Ok(agents
            .into_iter()
            .map(|agent| {
                let phase = self.get_phase(&agent.id);
                let queued_count = self
                    .storage
                    .list_queue(&agent.id)
                    .map(|q| q.len() as u32)
                    .unwrap_or(0);
                let pending_approvals = self
                    .storage
                    .count_pending_approvals(Some(&agent.id))
                    .unwrap_or(0);
                AgentStatusSummary {
                    agent,
                    phase,
                    queued_count,
                    pending_approvals,
                }
            })
            .collect())
    }
}

fn resolve_provider_credential(secrets: &dyn SecretStore, reference: &str) -> Option<String> {
    secrets
        .read(reference)
        .or_else(|| std::env::var(reference).ok())
}

#[async_trait]
impl ScoutAgentPort for NomiBotEngine {
    async fn run_prompt(
        &self,
        agent_id: &str,
        prompt: &str,
        _quiet: bool,
    ) -> Result<String, String> {
        let tid = self
            .storage
            .ensure_main_thread(agent_id)
            .map_err(|e| e.user_message().to_owned())?;
        match self
            .execute_agent_turn(agent_id, agent_id, &tid, prompt, vec![], vec![], None)
            .await
        {
            Ok(TurnOutcome::Reply { text, .. }) => Ok(text),
            Ok(TurnOutcome::AwaitingApproval { .. }) => Err(
                "This step needs your permission, and a workflow cannot wait for that yet. Give this crew member more access, or change the step.".into(),
            ),
            Ok(TurnOutcome::AwaitingAnswer { .. }) => Err(
                "This step asked you a question, and a workflow cannot wait for that yet. Add the answer to the step.".into(),
            ),
            Ok(TurnOutcome::HandOff { .. }) => Err(
                "This step was handed to another crew member. Choose that crew member for the step.".into(),
            ),
            Ok(TurnOutcome::Cancelled) => Err("This step was stopped.".into()),
            Err(e) => Err(e.user_message().to_owned()),
        }
    }

    fn emit_alert(&self, item_id: &str, title: &str, agent_id: &str) {
        let _ = self.live_tx.send(LiveNotification::FollowUpAlert {
            item_id: item_id.to_owned(),
            title: title.to_owned(),
            agent_id: agent_id.to_owned(),
        });
    }

    fn workflow_changed(&self, run: &WorkflowRunView) {
        self.emit_event(DomainEvent::WorkflowRunUpdated {
            run_id: run.id.clone(),
            workflow_id: run.workflow_id.clone(),
            status: run.status.clone(),
        });
    }
}

/// Adapter connecting `Arc<NomiBotEngine>` to `nomibot-host-gateway`.
///
/// A paired device acts for the person who owns this host, so it may only name that
/// person as the participant. It cannot speak as an agent or another member.
pub struct EngineGatewayAdapter(pub Arc<NomiBotEngine>);

impl EngineGatewayAdapter {
    fn authorize(&self, participant: Option<(&str, ParticipantKind)>) -> Result<(), CoreError> {
        let Some((participant_id, kind)) = participant else {
            return Ok(());
        };
        let owner = self.0.storage.local_actor_id()?;
        if kind == ParticipantKind::OrganizationMember && owner.as_deref() == Some(participant_id) {
            return Ok(());
        }
        Err(CoreError::permission_denied(
            "A paired device can only act as this host's owner.",
        ))
    }
}

#[async_trait]
impl GatewayEnginePort for EngineGatewayAdapter {
    fn host_id(&self) -> String {
        self.0.config.host_id.clone()
    }
    fn host_name(&self) -> String {
        self.0.config.host_name.clone()
    }
    async fn dispatch(&self, env: CommandEnvelope) -> Result<CommandOutcome, CoreError> {
        self.authorize(env.command.acting_participant())?;
        if env.command.names_host_folder() {
            return Err(CoreError::permission_denied(
                "Choose the folder on the computer that runs Nomi.",
            ));
        }
        self.0.dispatch_command(env).await
    }
    async fn query(&self, query: SnapshotQuery) -> Result<SnapshotResponse, CoreError> {
        self.authorize(query.acting_participant())?;
        if query.reads_host_files() {
            return Err(CoreError::permission_denied(
                "Open project files on the computer that runs Nomi.",
            ));
        }
        self.0.query_snapshot(query)
    }
    fn subscribe_events(&self) -> broadcast::Receiver<DomainEventEnvelope> {
        self.0.subscribe_events_rx()
    }
    fn subscribe_live(&self) -> broadcast::Receiver<LiveNotification> {
        self.0.subscribe_live_rx()
    }
    fn events_after(&self, after_seq: u64, limit: u32) -> Vec<DomainEventEnvelope> {
        self.0
            .storage
            .events_after(after_seq, limit)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod provider_credential_tests {
    use super::*;

    #[test]
    fn provider_credentials_prefer_secret_store_and_fall_back_to_environment() {
        let key = format!(
            "NOMIBOT_TEST_PROVIDER_KEY_{}",
            uuid::Uuid::new_v4().simple()
        );
        let previous = std::env::var_os(&key);
        let secrets = InMemorySecretStore::new();
        std::env::set_var(&key, "environment-value");

        assert_eq!(
            resolve_provider_credential(secrets.as_ref(), &key).as_deref(),
            Some("environment-value")
        );

        secrets.write(&key, "secret-store-value");
        assert_eq!(
            resolve_provider_credential(secrets.as_ref(), &key).as_deref(),
            Some("secret-store-value")
        );

        if let Some(previous) = previous {
            std::env::set_var(&key, previous);
        } else {
            std::env::remove_var(&key);
        }
    }
}
