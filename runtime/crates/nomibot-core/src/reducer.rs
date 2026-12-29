use crate::model::{FollowUpItem, FollowUpStatus, FollowUpTopic, PermissionLevel};
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolPermissionOutcome {
    Allow,
    AskUser,
    Deny,
}

/// Evaluates whether an agent may execute a tool given its permission level and tool metadata.
pub fn evaluate_tool_permission(
    level: PermissionLevel,
    read_only: bool,
    destructive: bool,
    always_allowed: bool,
) -> ToolPermissionOutcome {
    if always_allowed && !destructive {
        return ToolPermissionOutcome::Allow;
    }
    match level {
        PermissionLevel::FullAccess => ToolPermissionOutcome::Allow,
        PermissionLevel::Confined => {
            if destructive {
                ToolPermissionOutcome::AskUser
            } else {
                ToolPermissionOutcome::Allow
            }
        }
        PermissionLevel::Ask => {
            if read_only && !destructive {
                ToolPermissionOutcome::Allow
            } else {
                ToolPermissionOutcome::AskUser
            }
        }
    }
}

/// Pure ranking for Scout's "Today" follow-up list (max 3 items):
/// 1. Pinned items first
/// 2. Imminent deadlines (due within 24h) before missed deadlines before undated
/// 3. Replies & NextSteps before Ideas
/// 4. Round-robin diversity by agent so one noisy agent doesn't crowd out the rest
pub fn rank_scout_today(
    items: &[FollowUpItem],
    now_ms: u64,
    max_items: usize,
) -> Vec<FollowUpItem> {
    const DAY_MS: u64 = 86_400_000;
    let mut open: Vec<&FollowUpItem> = items
        .iter()
        .filter(|item| item.status == FollowUpStatus::Open)
        .filter(|item| item.snoozed_until_ms.is_none_or(|until| until <= now_ms))
        .collect();

    let bucket = |item: &FollowUpItem| -> u8 {
        if item.pinned {
            return 0;
        }
        if let Some(due) = item.due_at_ms {
            if due >= now_ms && due <= now_ms.saturating_add(DAY_MS) {
                return 1; // imminent
            }
            if due < now_ms {
                return 2; // overdue
            }
            return 3; // upcoming
        }
        match item.topic {
            FollowUpTopic::Deadlines => 4,
            FollowUpTopic::Replies => 4,
            FollowUpTopic::NextSteps => 5,
            FollowUpTopic::Ideas => 6,
        }
    };

    open.sort_by(|a, b| {
        let cmp = bucket(a).cmp(&bucket(b));
        if cmp != Ordering::Equal {
            return cmp;
        }
        match (a.due_at_ms, b.due_at_ms) {
            (Some(da), Some(db)) => da.cmp(&db),
            _ => b.updated_at_ms.cmp(&a.updated_at_ms),
        }
    });

    // Diversity pass: take one per agent first, then fill remaining slots.
    let mut picked: Vec<FollowUpItem> = Vec::new();
    let mut seen_agents: Vec<String> = Vec::new();
    let mut deferred: Vec<&FollowUpItem> = Vec::new();

    for item in open {
        if picked.len() >= max_items {
            break;
        }
        if item.pinned || !seen_agents.contains(&item.agent_id) {
            seen_agents.push(item.agent_id.clone());
            picked.push(item.clone());
        } else {
            deferred.push(item);
        }
    }

    for item in deferred {
        if picked.len() >= max_items {
            break;
        }
        picked.push(item.clone());
    }

    picked
}

/// Checks if a short user message is a trivial confirmation carrying no semantic memory signal.
pub fn should_retrieve_memories(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains('?') {
        return true;
    }
    let words = trimmed.split_whitespace().count();
    !(trimmed.chars().count() <= 16 && words <= 2)
}

/// Extracts `$skill-slug` tags from a composer message.
pub fn extract_skill_tags(text: &str) -> Vec<String> {
    let mut tags = Vec::new();
    for token in text.split_whitespace() {
        if let Some(raw) = token.strip_prefix('$') {
            let slug =
                raw.trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
            if !slug.is_empty()
                && slug.starts_with(|c: char| c.is_ascii_lowercase())
                && slug
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
                && !tags.iter().any(|t: &String| t == slug)
            {
                tags.push(slug.to_owned());
            }
        }
    }
    tags
}

/// Returns true if a local hour falls inside `[start_hour, end_hour)` (supports wrap-around).
pub fn is_within_alert_window(hour: u8, start_hour: u8, end_hour: u8) -> bool {
    if start_hour == end_hour {
        return true;
    }
    if start_hour < end_hour {
        hour >= start_hour && hour < end_hour
    } else {
        hour >= start_hour || hour < end_hour
    }
}

/// Detects whether a reply only promises future work without calling a tool.
pub fn promises_work(reply: &str) -> bool {
    const MARKERS: &[&str] = &[
        "i'll ",
        "i will ",
        "let me ",
        "i'm going to ",
        "i am going to ",
        "i'm now ",
        "i’ll ",
        "aku akan ",
        "saya akan ",
    ];
    let lower = reply.trim().to_lowercase();
    !lower.ends_with('?') && MARKERS.iter().any(|m| lower.contains(m))
}

/// Validates a read-only SQL query for Agent Tables (`query_data`).
pub fn is_read_only_sql(sql: &str) -> bool {
    let trimmed = sql.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Reject multiple statements separated by semicolons.
    let without_trailing = trimmed.trim_end_matches(';');
    if without_trailing.contains(';') {
        return false;
    }
    let first_word = without_trailing
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    matches!(
        first_word.as_str(),
        "SELECT" | "WITH" | "VALUES" | "EXPLAIN"
    )
}
