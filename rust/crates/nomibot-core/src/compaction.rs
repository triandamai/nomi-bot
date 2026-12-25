use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

pub const TURN_BUDGET_CHARS: usize = 120_000;
pub const KEEP_RECENT_ROUNDS: usize = 4;
const TRIMMED_KEEP_CHARS: usize = 600;
const TRIM_OVER_CHARS: usize = 1_500;
const TRIM_INPUT_OVER_CHARS: usize = 400;
const TRIMMED_MARK: &str = "[Trimmed to save room:";
const KEPT_WHOLE_TOOLS: &[&str] = &["read_skill", "read_plan", "read_guide"];

pub const CONTEXT_COMPACTION_THRESHOLD: f64 = 0.80;
pub const INEFFECTIVE_COMPACTION_LIMIT: u32 = 2;
pub const FAILED_COMPACTION_LIMIT: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompactionRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CompactionBlock {
    Text {
        text: String,
    },
    Thinking {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
    Media {
        name: String,
        data_len: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompactionMessage {
    pub role: CompactionRole,
    pub content: Vec<CompactionBlock>,
}

pub fn conversation_chars(messages: &[CompactionMessage]) -> usize {
    messages
        .iter()
        .flat_map(|m| &m.content)
        .map(|b| match b {
            CompactionBlock::Text { text } | CompactionBlock::Thinking { text } => text.len(),
            CompactionBlock::ToolResult { content, .. } => content.len(),
            CompactionBlock::ToolUse { input, .. } => input.to_string().len(),
            CompactionBlock::Media { data_len, .. } => (*data_len).min(40_000),
        })
        .sum()
}

pub fn compact_tool_results(
    messages: &mut [CompactionMessage],
    budget_chars: usize,
    keep_rounds: usize,
) -> usize {
    let rounds: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            m.role == CompactionRole::Assistant
                && m.content
                    .iter()
                    .any(|b| matches!(b, CompactionBlock::ToolUse { .. }))
        })
        .map(|(i, _)| i)
        .collect();

    let mut trimmed = 0;

    let media_keep = keep_rounds.min(2);
    if let Some(&media_kept_from) = rounds
        .len()
        .checked_sub(media_keep)
        .and_then(|i| rounds.get(i))
    {
        for message in &mut messages[..media_kept_from] {
            let is_tool_result_msg = message
                .content
                .iter()
                .any(|b| matches!(b, CompactionBlock::ToolResult { .. }));
            if !is_tool_result_msg {
                continue;
            }
            for block in &mut message.content {
                if let CompactionBlock::Media { name, .. } = block {
                    *block = CompactionBlock::Text {
                        text: format!("{TRIMMED_MARK} earlier image: {name}]"),
                    };
                    trimmed += 1;
                }
            }
        }
    }

    if conversation_chars(messages) <= budget_chars {
        return trimmed;
    }
    let Some(&kept_from) = rounds
        .len()
        .checked_sub(keep_rounds)
        .and_then(|i| rounds.get(i))
    else {
        return trimmed;
    };

    let kept_whole: HashSet<String> = messages
        .iter()
        .flat_map(|m| &m.content)
        .filter_map(|b| match b {
            CompactionBlock::ToolUse { id, name, .. }
                if KEPT_WHOLE_TOOLS.contains(&name.as_str()) =>
            {
                Some(id.clone())
            }
            _ => None,
        })
        .collect();

    for message in &mut messages[..kept_from] {
        for block in &mut message.content {
            match block {
                CompactionBlock::ToolResult {
                    tool_use_id,
                    content,
                    ..
                } => {
                    if content.len() > TRIM_OVER_CHARS
                        && !content.contains(TRIMMED_MARK)
                        && !kept_whole.contains(tool_use_id)
                    {
                        *content = trim_result(content);
                        trimmed += 1;
                    }
                }
                CompactionBlock::ToolUse { input, .. } => trimmed += trim_input(input),
                CompactionBlock::Media { name, .. } => {
                    *block = CompactionBlock::Text {
                        text: format!("{TRIMMED_MARK} earlier image: {name}]"),
                    };
                    trimmed += 1;
                }
                _ => {}
            }
        }
    }
    trimmed
}

fn trim_input(value: &mut Value) -> usize {
    match value {
        Value::String(text)
            if text.chars().count() > TRIM_INPUT_OVER_CHARS && !text.starts_with(TRIMMED_MARK) =>
        {
            let lines = text.lines().count();
            *text = format!(
                "{TRIMMED_MARK} {} chars ({lines} lines) sent earlier; read file again if needed.]",
                text.chars().count()
            );
            1
        }
        Value::Array(items) => items.iter_mut().map(trim_input).sum(),
        Value::Object(fields) => fields.values_mut().map(trim_input).sum(),
        _ => 0,
    }
}

fn trim_result(content: &str) -> String {
    let kept: String = content.chars().take(TRIMMED_KEEP_CHARS).collect();
    let dropped = content.chars().count() - kept.chars().count();
    format!(
        "{kept}\n…\n{TRIMMED_MARK} {dropped} more chars of an earlier tool result. Call the tool again if needed.]"
    )
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextCategoryBreakdown {
    pub system_tokens: u32,
    pub skills_tokens: u32,
    pub memory_tokens: u32,
    pub tools_tokens: u32,
    pub history_tokens: u32,
}

impl ContextCategoryBreakdown {
    pub fn total(&self) -> u32 {
        self.system_tokens
            + self.skills_tokens
            + self.memory_tokens
            + self.tools_tokens
            + self.history_tokens
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextBudgetState {
    pub used_tokens: u32,
    pub context_window: u32,
    pub breakdown: ContextCategoryBreakdown,
    pub ineffective_compactions: u32,
    pub failed_compactions: u32,
    pub last_compacted_at_ms: Option<u64>,
}

impl ContextBudgetState {
    pub fn new(context_window: u32) -> Self {
        Self {
            used_tokens: 0,
            context_window: context_window.max(1),
            breakdown: ContextCategoryBreakdown::default(),
            ineffective_compactions: 0,
            failed_compactions: 0,
            last_compacted_at_ms: None,
        }
    }

    pub fn usage_ratio(&self) -> f64 {
        self.used_tokens as f64 / self.context_window.max(1) as f64
    }

    pub fn should_compact(&self) -> bool {
        if self.ineffective_compactions >= INEFFECTIVE_COMPACTION_LIMIT
            || self.failed_compactions >= FAILED_COMPACTION_LIMIT
        {
            return false;
        }
        self.usage_ratio() >= CONTEXT_COMPACTION_THRESHOLD
    }

    pub fn record_compaction_result(&mut self, before: u32, after: u32, at_ms: u64) {
        self.used_tokens = after;
        self.last_compacted_at_ms = Some(at_ms);
        let threshold_after = (before as f64 * (CONTEXT_COMPACTION_THRESHOLD - 0.10)) as u32;
        if after >= before || after > threshold_after {
            self.ineffective_compactions += 1;
        } else {
            self.ineffective_compactions = 0;
            self.failed_compactions = 0;
        }
    }

    pub fn record_compaction_failure(&mut self) {
        self.failed_compactions += 1;
    }
}
