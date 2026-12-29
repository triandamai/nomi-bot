use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    #[default]
    Pending,
    Accepted,
    Declined,
    Expired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
    #[default]
    Pending,
    InProgress,
    Done,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: String,
    pub title: String,
    pub status: TodoStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SubagentStatus {
    #[default]
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SubagentStepKind {
    Read,
    Search,
    Edit,
    Command,
    Web,
    #[default]
    Tool,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubagentStep {
    pub id: String,
    pub kind: SubagentStepKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskQuestionItem {
    pub id: String,
    pub question: String,
    pub detail: Option<String>,
    pub options: Vec<String>,
    pub multi_select: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text {
        text: String,
    },
    Reasoning {
        text: String,
    },
    ToolCall {
        call_id: String,
        name: String,
        input: Value,
        output: Option<String>,
        is_error: bool,
    },
    SubagentCard {
        subagent_id: String,
        title: String,
        role: Option<String>,
        status: SubagentStatus,
        steps: Vec<SubagentStep>,
        summary: Option<String>,
    },
    AskUser {
        request_id: String,
        questions: Vec<AskQuestionItem>,
        answered: bool,
    },
    Approval {
        request_id: String,
        tool_name: String,
        summary: String,
        target_path: Option<String>,
        status: ApprovalStatus,
    },
    Plan {
        version: u32,
        title: String,
        markdown: String,
    },
    Todos {
        items: Vec<TodoItem>,
    },
    Table {
        title: Option<String>,
        columns: Vec<String>,
        rows: Vec<Value>,
        truncated: bool,
    },
    Stopped {
        reason: String,
        tasks: Vec<String>,
    },
    FileArtifact {
        path: String,
        label: String,
        mime_type: Option<String>,
    },
    SkillSuggestion {
        slug: String,
        name: String,
        description: String,
        skill_md: String,
        accepted: Option<bool>,
    },
}
