use crate::runtime::{AgentRuntime, TurnInput, TurnOutcome};
use async_trait::async_trait;
use futures_util::StreamExt;
use nomibot_core::*;
use nomibot_llm::{
    EmbeddingProvider, LlmContentBlock, LlmMessage, LlmProvider, LlmRequest, LlmRole,
    LlmStreamEvent, StopReason, ToolDefinition,
};
use nomibot_plugins::{
    ContextRegistry, ContextRequest, SkillEngine, ToolContext, ToolRegistry,
};
use nomibot_storage::{now_ms, Storage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::sync::broadcast;

const MAX_CONTINUATIONS: u32 = 2;
const MAX_CUT_OFF_RETRIES: u32 = 3;
const REPEATED_FAILURE_LIMIT: u32 = 3;
const ANSWER_NOW: &str = "You haven't written a reply yet. Write your answer to the user now.";
const DO_IT_NOW: &str = "Don't just say you will do it — call the appropriate tool now and report the actual result.";

const DECLINED: &str = "The user declined this. Don't try it again unless they ask for it.";
const APPROVAL_DETAIL_LIMIT: usize = 2_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ToolCall {
    id: String,
    name: String,
    input: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PausedTurn {
    pub agent_id: String,
    pub conversation_id: String,
    pub thread_id: String,
    pub workspace_dir: String,
    pub user_text: String,
    pub skill_tags: Vec<String>,
    pub context_refs: Vec<ContextRef>,
    messages: Vec<LlmMessage>,
    finished: Vec<LlmContentBlock>,
    waiting: Vec<ToolCall>,
}

impl PausedTurn {
    fn key(request_id: &str) -> String {
        format!("paused_turn.{request_id}")
    }

    fn save(&self, storage: &Storage, request_id: &str) -> Result<(), CoreError> {
        let raw = serde_json::to_string(self)
            .map_err(|e| CoreError::runtime(format!("Could not save the paused reply: {e}"), false))?;
        storage.set_meta(&Self::key(request_id), &raw)
    }

    pub fn load(storage: &Storage, request_id: &str) -> Result<Option<Self>, CoreError> {
        let raw = storage.get_meta(&Self::key(request_id))?;
        Ok(raw.and_then(|raw| serde_json::from_str(&raw).ok()))
    }

    pub fn delete(storage: &Storage, request_id: &str) -> Result<(), CoreError> {
        storage.delete_meta(&Self::key(request_id))
    }
}

struct Resumed {
    approved: bool,
    finished: Vec<LlmContentBlock>,
    waiting: Vec<ToolCall>,
}

#[derive(Default)]
struct TurnProgress {
    blocks: Vec<ContentBlock>,
    ran_tools: bool,
    failures: HashMap<String, u32>,
}

enum ToolRound {
    Finished(Vec<LlmContentBlock>),
    Ended(Box<TurnOutcome>),
}

impl ToolRound {
    fn ended(outcome: TurnOutcome) -> Self {
        Self::Ended(Box::new(outcome))
    }
}

/// Embedded Nomi-inspired resilient streaming agent loop:
/// - Cache-friendly prompt assembly (`Soul -> Skill Index -> Memories -> Context -> Dynamic Meta`)
/// - Prefix-preserving tool compaction (`compact_tool_results`)
/// - Self-healing guards (`end_on_the_person`, `promises_work` nudge, `cut_off` retry, `repeated_failure_limit`)
/// - Interactive `ask_user` cards, `approval` pauses, `update_todos`, `write_plan`, inline `spawn_subagent`
pub struct NativeEngineRuntime {
    storage: Storage,
    provider: Arc<dyn LlmProvider>,
    embeddings: Arc<dyn EmbeddingProvider>,
    tools: ToolRegistry,
    skills: Arc<SkillEngine>,
    context: ContextRegistry,
    live_tx: broadcast::Sender<LiveNotification>,
}

impl NativeEngineRuntime {
    pub fn new(
        storage: Storage,
        provider: Arc<dyn LlmProvider>,
        embeddings: Arc<dyn EmbeddingProvider>,
        tools: ToolRegistry,
        skills: Arc<SkillEngine>,
        context: ContextRegistry,
        live_tx: broadcast::Sender<LiveNotification>,
    ) -> Self {
        Self { storage, provider, embeddings, tools, skills, context, live_tx }
    }

    async fn assemble_system_prompt(&self, input: &TurnInput) -> String {
        let mut sections = Vec::new();

        // [1] Static Layered Soul
        if !input.agent.system_soul.trim().is_empty() {
            sections.push(input.agent.system_soul.clone());
        } else {
            sections.push(format!("You are {}, {}. Be concise, accurate, and action-oriented.", input.agent.name, input.agent.title));
        }

        // [2] Active Skill Index (lazy body load via read_skill)
        let ws = PathBuf::from(&input.agent.workspace_dir);
        if let Some(index) = self.skills.build_index_block(Some(&input.agent.id), Some(&ws)) {
            sections.push(index);
        }

        // Explicit `$skill` tags injected directly for this turn
        for tag in &input.skill_tags {
            if let Some(md) = self.skills.read_skill(tag, Some(&input.agent.id), Some(&ws)) {
                sections.push(format!("## Active Skill: {tag}\n{md}"));
            }
        }

        // [3] Long-term memories (skip trivial confirmations)
        if input.agent.uses_memory && should_retrieve_memories(&input.user_text) {
            let emb = self.embeddings.embed(&input.user_text).await.ok();
            let cfg = self.storage.load_memory_backend_config().unwrap_or_default();
            let hits = self
                .storage
                .search_memories_hybrid(&input.user_text, emb.as_deref(), Some(&input.agent.id), cfg.min_similarity, 6)
                .unwrap_or_default();
            if !hits.is_empty() {
                let ids: Vec<String> = hits.iter().map(|m| m.id.clone()).collect();
                let _ = self.storage.mark_memories_used(&ids);
                let mem_lines: Vec<String> = hits.into_iter().map(|m| format!("- ({:?}) {}", m.kind, m.content)).collect();
                sections.push(format!("What you remember about the user:\n{}", mem_lines.join("\n")));
            }
        }

        // [4] Pluggable Context Providers
        let ctx_blocks = self
            .context
            .assemble(
                &self.storage,
                &ContextRequest {
                    agent_id: input.agent.id.clone(),
                    conversation_id: input.conversation_id.clone(),
                    thread_id: input.thread_id.clone(),
                    workspace_dir: ws,
                },
            )
            .await;
        for blk in ctx_blocks {
            sections.push(format!("## {}\n{}", blk.heading, blk.body));
        }

        // [5] Explicit @context references
        for cref in &input.context_refs {
            sections.push(format!("## Context ({})\nURI: {}", cref.label, cref.uri));
        }

        // [6] Execution discipline rules
        sections.push("When a task needs tools, invoke them directly instead of promising to do it later. Never reveal secrets or API keys.".into());

        sections.join("\n\n")
    }

    fn build_tool_definitions(&self, agent: &AgentProfile) -> Vec<ToolDefinition> {
        let mut defs: Vec<ToolDefinition> = self
            .tools
            .list_specs()
            .into_iter()
            .filter(|s| agent.enabled_tools.is_empty() || agent.enabled_tools.iter().any(|t| t == &s.name) || s.source == "builtin" || s.source.starts_with("mcp:") || s.source.starts_with("custom:"))
            .map(|s| ToolDefinition { name: s.name, description: s.description, input_schema: s.input_schema })
            .collect();

        // Engine-level coordination & interactive tools
        defs.push(ToolDefinition {
            name: "ask_user".into(),
            description: "Ask the user clarifying questions with selectable options and pause until they reply.".into(),
            input_schema: json!({"type":"object","properties":{"questions":{"type":"array","items":{"type":"object","properties":{"id":{"type":"string"},"question":{"type":"string"},"options":{"type":"array","items":{"type":"string"}},"multi_select":{"type":"boolean"}},"required":["question"]}}},"required":["questions"]}),
        });
        defs.push(ToolDefinition {
            name: "update_todos".into(),
            description: "Update the visible checklist of steps for a multi-step task.".into(),
            input_schema: json!({"type":"object","properties":{"items":{"type":"array","items":{"type":"object","properties":{"id":{"type":"string"},"title":{"type":"string"},"status":{"type":"string","enum":["pending","in_progress","done","skipped"]}},"required":["title","status"]}}},"required":["items"]}),
        });
        defs.push(ToolDefinition {
            name: "write_plan".into(),
            description: "Save a structured markdown plan card in the conversation.".into(),
            input_schema: json!({"type":"object","properties":{"title":{"type":"string"},"markdown":{"type":"string"}},"required":["title","markdown"]}),
        });
        defs.push(ToolDefinition {
            name: "spawn_subagent".into(),
            description: "Run an isolated ephemeral sub-agent on a focused subtask and return its summary.".into(),
            input_schema: json!({"type":"object","properties":{"title":{"type":"string"},"role":{"type":"string"},"prompt":{"type":"string"}},"required":["title","prompt"]}),
        });
        defs.push(ToolDefinition {
            name: "delegate_to_agent".into(),
            description: "Hand the conversation or a task over to another specialist agent.".into(),
            input_schema: json!({"type":"object","properties":{"target_agent_id":{"type":"string"},"task":{"type":"string"}},"required":["target_agent_id","task"]}),
        });
        defs
    }

    fn load_history(&self, conversation_id: &str, thread_id: &str) -> Vec<LlmMessage> {
        let msgs = self.storage.list_messages(conversation_id, thread_id, 40).unwrap_or_default();
        let mut out = Vec::new();
        for m in msgs {
            let msg = match m.role {
                MessageRole::User => LlmMessage::user_text(m.text),
                MessageRole::Assistant => LlmMessage::assistant_text(m.text),
                _ => continue,
            };
            out.push(msg);
        }
        // Prevent consecutive assistant turn at tail (Gemini/Anthropic requirement)
        if out.last().is_some_and(|m| m.role == LlmRole::Assistant) {
            out.push(LlmMessage::user_text("Please continue and answer my request."));
        }
        out
    }

    fn emit_phase(&self, input: &TurnInput, phase: AgentPhase, detail: Option<String>) {
        let _ = self.live_tx.send(LiveNotification::AgentPhaseChanged {
            agent_id: input.agent.id.clone(),
            conversation_id: input.conversation_id.clone(),
            thread_id: input.thread_id.clone(),
            phase,
            detail,
        });
    }
}

fn compact_llm_messages(messages: &mut [LlmMessage]) {
    let mut cm: Vec<CompactionMessage> = messages
        .iter()
        .map(|m| CompactionMessage {
            role: if m.role == LlmRole::Assistant { CompactionRole::Assistant } else { CompactionRole::User },
            content: m
                .content
                .iter()
                .map(|b| match b {
                    LlmContentBlock::Text(text) => CompactionBlock::Text { text: text.clone() },
                    LlmContentBlock::Thinking(text) => CompactionBlock::Thinking { text: text.clone() },
                    LlmContentBlock::ToolUse { id, name, input } => CompactionBlock::ToolUse { id: id.clone(), name: name.clone(), input: input.clone() },
                    LlmContentBlock::ToolResult { tool_use_id, content, is_error } => CompactionBlock::ToolResult { tool_use_id: tool_use_id.clone(), content: content.clone(), is_error: *is_error },
                })
                .collect(),
        })
        .collect();

    if compact_tool_results(&mut cm, TURN_BUDGET_CHARS, KEEP_RECENT_ROUNDS) > 0 {
        for (orig, comp) in messages.iter_mut().zip(cm) {
            orig.content = comp
                .content
                .into_iter()
                .map(|b| match b {
                    CompactionBlock::Text { text } => LlmContentBlock::Text(text),
                    CompactionBlock::Thinking { text } => LlmContentBlock::Thinking(text),
                    CompactionBlock::ToolUse { id, name, input } => LlmContentBlock::ToolUse { id, name, input },
                    CompactionBlock::ToolResult { tool_use_id, content, is_error } => LlmContentBlock::ToolResult { tool_use_id, content, is_error },
                    CompactionBlock::Media { name, .. } => LlmContentBlock::Text(format!("[image: {name}]")),
                })
                .collect();
        }
    }
}

impl NativeEngineRuntime {
    pub async fn resume_turn(&self, input: TurnInput, paused: PausedTurn, approved: bool) -> Result<TurnOutcome, CoreError> {
        let resumed = Resumed { approved, finished: paused.finished, waiting: paused.waiting };
        self.run_rounds(input, paused.messages, Some(resumed)).await
    }

    async fn run_rounds(
        &self,
        input: TurnInput,
        mut messages: Vec<LlmMessage>,
        resumed: Option<Resumed>,
    ) -> Result<TurnOutcome, CoreError> {
        let system = self.assemble_system_prompt(&input).await;
        let tools = self.build_tool_definitions(&input.agent);
        let budget = input.agent.max_tool_turns.max(1);
        let mut progress = TurnProgress::default();
        let mut nudged = false;
        let mut asked_for_answer = false;
        let mut cut_off_retries = 0u32;
        let mut total_in = 0u32;
        let mut total_out = 0u32;

        if let Some(Resumed { approved, finished, waiting }) = resumed {
            match self.run_tool_calls(&input, &messages, waiting, finished, Some(approved), &mut progress).await? {
                ToolRound::Finished(results) => messages.push(LlmMessage { role: LlmRole::User, content: results }),
                ToolRound::Ended(outcome) => return Ok(*outcome),
            }
        }

        for _step in 0..budget * (1 + MAX_CONTINUATIONS) {
            if input.cancel_flag.load(Ordering::Relaxed) {
                self.emit_phase(&input, AgentPhase::Stopped, None);
                return Ok(TurnOutcome::Cancelled);
            }

            compact_llm_messages(&mut messages);
            self.emit_phase(&input, AgentPhase::Thinking, Some(self.provider.model_label().to_owned()));

            let req = LlmRequest {
                system: system.clone(),
                messages: messages.clone(),
                tools: tools.clone(),
                max_tokens: 4096,
                reasoning: true,
            };

            let mut stream = self.provider.complete_stream(req).await.map_err(CoreError::from)?;
            let mut resp_content: Vec<LlmContentBlock> = Vec::new();
            let mut text_buf = String::new();
            let mut think_buf = String::new();
            let mut stop_reason = StopReason::EndTurn;

            while let Some(ev) = stream.next().await {
                if input.cancel_flag.load(Ordering::Relaxed) {
                    self.emit_phase(&input, AgentPhase::Stopped, None);
                    return Ok(TurnOutcome::Cancelled);
                }
                match ev.map_err(CoreError::from)? {
                    LlmStreamEvent::TextDelta(text) => {
                        text_buf.push_str(&text);
                        let _ = self.live_tx.send(LiveNotification::TextDelta {
                            agent_id: input.agent.id.clone(),
                            conversation_id: input.conversation_id.clone(),
                            thread_id: input.thread_id.clone(),
                            delta: text,
                        });
                    }
                    LlmStreamEvent::ThinkingDelta(text) => {
                        think_buf.push_str(&text);
                        let _ = self.live_tx.send(LiveNotification::ThinkingDelta {
                            agent_id: input.agent.id.clone(),
                            conversation_id: input.conversation_id.clone(),
                            thread_id: input.thread_id.clone(),
                            delta: text,
                        });
                    }
                    LlmStreamEvent::ToolUseComplete { id, name, input: args } => {
                        resp_content.push(LlmContentBlock::ToolUse { id, name, input: args });
                    }
                    LlmStreamEvent::Usage { input_tokens, output_tokens } => {
                        total_in += input_tokens as u32;
                        total_out += output_tokens as u32;
                        let _ = self.live_tx.send(LiveNotification::ContextUsageUpdated {
                            agent_id: input.agent.id.clone(),
                            thread_id: input.thread_id.clone(),
                            used_tokens: (input_tokens + output_tokens) as u32,
                            context_window: self.provider.context_window(),
                        });
                    }
                    LlmStreamEvent::Done { stop_reason: sr } => stop_reason = sr,
                }
            }

            if !think_buf.trim().is_empty() {
                progress.blocks.push(ContentBlock::Reasoning { text: think_buf.trim().to_owned() });
                resp_content.insert(0, LlmContentBlock::Thinking(think_buf));
            }
            if !text_buf.trim().is_empty() {
                resp_content.push(LlmContentBlock::Text(text_buf.clone()));
            }

            let tool_calls: Vec<ToolCall> = resp_content
                .iter()
                .filter_map(|b| match b {
                    LlmContentBlock::ToolUse { id, name, input } => Some(ToolCall { id: id.clone(), name: name.clone(), input: input.clone() }),
                    _ => None,
                })
                .collect();

            if stop_reason != StopReason::ToolUse || tool_calls.is_empty() {
                let reply = text_buf.trim().to_owned();
                if stop_reason == StopReason::MaxTokens && reply.is_empty() && cut_off_retries < MAX_CUT_OFF_RETRIES {
                    cut_off_retries += 1;
                    messages.push(LlmMessage::user_text("Your last reply was cut off. Continue in smaller steps."));
                    continue;
                }
                if reply.is_empty() && !asked_for_answer {
                    asked_for_answer = true;
                    messages.push(LlmMessage::user_text(ANSWER_NOW));
                    continue;
                }
                if !nudged && !progress.ran_tools && !tools.is_empty() && promises_work(&reply) {
                    nudged = true;
                    messages.push(LlmMessage { role: LlmRole::Assistant, content: resp_content });
                    messages.push(LlmMessage::user_text(DO_IT_NOW));
                    continue;
                }
                self.emit_phase(&input, AgentPhase::Idle, None);
                return Ok(TurnOutcome::Reply {
                    text: if reply.is_empty() { "I couldn't produce a reply for that request.".into() } else { reply },
                    blocks: progress.blocks,
                    input_tokens: total_in,
                    output_tokens: total_out,
                });
            }

            messages.push(LlmMessage { role: LlmRole::Assistant, content: resp_content });
            match self.run_tool_calls(&input, &messages, tool_calls, Vec::new(), None, &mut progress).await? {
                ToolRound::Finished(results) => messages.push(LlmMessage { role: LlmRole::User, content: results }),
                ToolRound::Ended(outcome) => return Ok(*outcome),
            }
        }

        self.emit_phase(&input, AgentPhase::Failed, Some("Step limit reached".into()));
        Err(CoreError::runtime("Agent reached its step limit before finishing.", false))
    }

    async fn run_tool_calls(
        &self,
        input: &TurnInput,
        messages: &[LlmMessage],
        calls: Vec<ToolCall>,
        mut results: Vec<LlmContentBlock>,
        first_call_approved: Option<bool>,
        progress: &mut TurnProgress,
    ) -> Result<ToolRound, CoreError> {
        let tool_ctx = ToolContext {
            agent_id: input.agent.id.clone(),
            agent_name: input.agent.name.clone(),
            conversation_id: input.conversation_id.clone(),
            thread_id: input.thread_id.clone(),
            workspace_dir: PathBuf::from(&input.agent.workspace_dir),
            confined: input.agent.permission_level == PermissionLevel::Confined,
        };

        for (index, call) in calls.iter().enumerate() {
            let ToolCall { id: call_id, name, input: args } = call.clone();
            let decision = if index == 0 { first_call_approved } else { None };
            self.emit_phase(input, AgentPhase::CallingTool, Some(name.clone()));

            // Engine-handled tools
            match name.as_str() {
                "ask_user" => {
                    let req_id = uuid::Uuid::new_v4().to_string();
                    let qs = parse_ask_questions(&args);
                    progress.blocks.push(ContentBlock::AskUser { request_id: req_id.clone(), questions: qs.clone(), answered: false });
                    self.emit_phase(input, AgentPhase::WaitingAnswer, None);
                    return Ok(ToolRound::ended(TurnOutcome::AwaitingAnswer { request_id: req_id, questions: qs, blocks: std::mem::take(&mut progress.blocks) }));
                }
                "update_todos" => {
                    let items: Vec<TodoItem> = args
                        .get("items")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .enumerate()
                                .map(|(i, v)| TodoItem {
                                    id: v.get("id").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| format!("t{}", i + 1)),
                                    title: v.get("title").and_then(Value::as_str).unwrap_or("Step").to_owned(),
                                    status: serde_json::from_value(v.get("status").cloned().unwrap_or(json!("pending"))).unwrap_or(TodoStatus::Pending),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    progress.blocks.push(ContentBlock::Todos { items });
                    results.push(LlmContentBlock::ToolResult { tool_use_id: call_id, content: "Todos updated.".into(), is_error: false });
                    continue;
                }
                "write_plan" => {
                    let title = args.get("title").and_then(Value::as_str).unwrap_or("Plan").to_owned();
                    let md = args.get("markdown").and_then(Value::as_str).unwrap_or("").to_owned();
                    progress.blocks.push(ContentBlock::Plan { version: 1, title, markdown: md });
                    results.push(LlmContentBlock::ToolResult { tool_use_id: call_id, content: "Plan saved in chat.".into(), is_error: false });
                    continue;
                }
                "delegate_to_agent" => {
                    let target = args.get("target_agent_id").and_then(Value::as_str).unwrap_or("").to_owned();
                    let task = args.get("task").and_then(Value::as_str).unwrap_or("").to_owned();
                    self.emit_phase(input, AgentPhase::Idle, None);
                    return Ok(ToolRound::ended(TurnOutcome::HandOff { target_agent_id: target, task }));
                }
                "spawn_subagent" => {
                    let sub_id = uuid::Uuid::new_v4().to_string();
                    let title = args.get("title").and_then(Value::as_str).unwrap_or("Sub-agent").to_owned();
                    let role = args.get("role").and_then(Value::as_str).map(str::to_owned);
                    let sub_prompt = args.get("prompt").and_then(Value::as_str).unwrap_or("").to_owned();
                    let _ = self.live_tx.send(LiveNotification::SubagentUpdated {
                        conversation_id: input.conversation_id.clone(),
                        thread_id: input.thread_id.clone(),
                        subagent_id: sub_id.clone(),
                        title: title.clone(),
                        status: "running".into(),
                        step: Some(SubagentStep { id: format!("{sub_id}:start"), kind: SubagentStepKind::Text, text: sub_prompt.chars().take(120).collect() }),
                        summary: None,
                    });
                    let sub_req = LlmRequest {
                        system: format!("You are a focused sub-agent ({}). Return a concise summary only.", role.as_deref().unwrap_or("Specialist")),
                        messages: vec![LlmMessage::user_text(sub_prompt)],
                        tools: vec![],
                        max_tokens: 1500,
                        reasoning: false,
                    };
                    let sub_out = match self.provider.complete_stream(sub_req).await {
                        Ok(s) => nomibot_llm::collect_stream(s).await.map(|r| r.text()).unwrap_or_else(|e| e.message),
                        Err(e) => e.message,
                    };
                    let _ = self.live_tx.send(LiveNotification::SubagentUpdated {
                        conversation_id: input.conversation_id.clone(),
                        thread_id: input.thread_id.clone(),
                        subagent_id: sub_id.clone(),
                        title: title.clone(),
                        status: "completed".into(),
                        step: None,
                        summary: Some(sub_out.clone()),
                    });
                    progress.blocks.push(ContentBlock::SubagentCard {
                        subagent_id: sub_id,
                        title,
                        role,
                        status: SubagentStatus::Completed,
                        steps: vec![],
                        summary: Some(sub_out.clone()),
                    });
                    results.push(LlmContentBlock::ToolResult { tool_use_id: call_id, content: sub_out, is_error: false });
                    continue;
                }
                _ => {}
            }

            if decision == Some(false) {
                results.push(LlmContentBlock::ToolResult { tool_use_id: call_id, content: DECLINED.into(), is_error: true });
                continue;
            }

            // Permission check for registered tools
            if let Some(plugin) = self.tools.get(&name) {
                let spec = plugin.spec();
                let always_ok = self.storage.is_tool_always_allowed(&input.agent.id, &name).unwrap_or(false);
                if decision.is_none() && evaluate_tool_permission(input.agent.permission_level, spec.read_only, spec.destructive, always_ok) == ToolPermissionOutcome::AskUser {
                    let req_id = uuid::Uuid::new_v4().to_string();
                    let summary = approval_summary(&name, &args);
                    let target_path = args.get("path").and_then(Value::as_str).map(str::to_owned);
                    PausedTurn {
                        agent_id: input.agent.id.clone(),
                        conversation_id: input.conversation_id.clone(),
                        thread_id: input.thread_id.clone(),
                        workspace_dir: input.agent.workspace_dir.clone(),
                        user_text: input.user_text.clone(),
                        skill_tags: input.skill_tags.clone(),
                        context_refs: input.context_refs.clone(),
                        messages: messages.to_vec(),
                        finished: results,
                        waiting: calls[index..].to_vec(),
                    }
                    .save(&self.storage, &req_id)?;
                    self.storage.insert_approval(&req_id, &input.agent.id, &input.conversation_id, &input.thread_id, &name, &summary, target_path.as_deref())?;
                    progress.blocks.push(ContentBlock::Approval {
                        request_id: req_id.clone(),
                        tool_name: name.clone(),
                        summary: summary.clone(),
                        target_path: target_path.clone(),
                        status: ApprovalStatus::Pending,
                    });
                    self.emit_phase(input, AgentPhase::WaitingApproval, Some(name.clone()));
                    return Ok(ToolRound::ended(TurnOutcome::AwaitingApproval { request_id: req_id, tool_name: name, summary, target_path, blocks: std::mem::take(&mut progress.blocks) }));
                }
            }

            let outcome = self.tools.execute(&name, &tool_ctx, args.clone()).await;
            progress.ran_tools = true;
            if let Some(blk) = outcome.block {
                progress.blocks.push(blk);
            }
            progress.blocks.push(ContentBlock::ToolCall {
                call_id: call_id.clone(),
                name: name.clone(),
                input: args.clone(),
                output: Some(outcome.text.chars().take(400).collect()),
                is_error: outcome.is_error,
            });
            if outcome.is_error {
                let sig = format!("{name}:{}", outcome.text.chars().take(80).collect::<String>());
                let cnt = progress.failures.entry(sig).or_insert(0);
                *cnt += 1;
                if *cnt >= REPEATED_FAILURE_LIMIT {
                    self.emit_phase(input, AgentPhase::Failed, Some("Repeated tool failure".into()));
                    return Err(CoreError::runtime(
                        format!("Stopped after repeating a failing '{name}' call {REPEATED_FAILURE_LIMIT} times: {}", outcome.text),
                        false,
                    ));
                }
            }
            results.push(LlmContentBlock::ToolResult {
                tool_use_id: call_id,
                content: outcome.text,
                is_error: outcome.is_error,
            });
        }

        Ok(ToolRound::Finished(results))
    }
}

#[async_trait]
impl AgentRuntime for NativeEngineRuntime {
    async fn run_turn(&self, input: TurnInput) -> Result<TurnOutcome, CoreError> {
        let mut messages = self.load_history(&input.conversation_id, &input.thread_id);
        if messages.last().is_none_or(|m| m.role != LlmRole::User) {
            messages.push(LlmMessage::user_text(input.user_text.clone()));
        }
        self.run_rounds(input, messages, None).await
    }
}

fn approval_summary(tool_name: &str, args: &Value) -> String {
    if let ("run_command", Some(command)) = (tool_name, args.get("command").and_then(Value::as_str)) {
        return format!("Run `{command}`");
    }
    let details = args.to_string();
    let hidden = details.chars().count().saturating_sub(APPROVAL_DETAIL_LIMIT);
    let shown: String = details.chars().take(APPROVAL_DETAIL_LIMIT).collect();
    let rest = if hidden > 0 { format!("… ({hidden} more characters not shown)") } else { String::new() };
    format!("Run `{tool_name}` with {shown}{rest}")
}

fn parse_ask_questions(args: &Value) -> Vec<AskQuestionItem> {
    args.get("questions")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(i, q)| AskQuestionItem {
                    id: q.get("id").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| format!("q{}", i + 1)),
                    question: q.get("question").and_then(Value::as_str).unwrap_or("Clarification needed").to_owned(),
                    detail: q.get("detail").and_then(Value::as_str).map(str::to_owned),
                    options: q
                        .get("options")
                        .and_then(Value::as_array)
                        .map(|opts| opts.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                        .unwrap_or_default(),
                    multi_select: q.get("multi_select").and_then(Value::as_bool).unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn make_assistant_message(conversation_id: &str, thread_id: &str, agent: &AgentProfile, text: String, blocks: Vec<ContentBlock>) -> MessageView {
    MessageView {
        id: uuid::Uuid::new_v4().to_string(),
        conversation_id: conversation_id.to_owned(),
        thread_id: thread_id.to_owned(),
        role: MessageRole::Assistant,
        sender_name: agent.name.clone(),
        sender_agent_id: Some(agent.id.clone()),
        text,
        blocks,
        created_at_ms: now_ms(),
    }
}
