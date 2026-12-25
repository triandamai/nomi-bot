//! Project automations: a trigger, a task plan to start, and limits on how often it may run.

use crate::error::CoreError;
use crate::plan::TaskPlanDraft;
use serde::{Deserialize, Serialize};

pub const MIN_INTERVAL_MINUTES: u32 = 5;
pub const MAX_INTERVAL_MINUTES: u32 = 60 * 24 * 30;
const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 24 * 60 * MINUTE_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationEvent {
    PlanSucceeded,
    PlanFailed,
    ArtifactApproved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AutomationTrigger {
    Manual,
    Interval {
        every_minutes: u32,
    },
    /// Once a day, at a minute counted from midnight UTC.
    Daily {
        utc_minute: u32,
    },
    /// When something happens in the same project.
    Event {
        event: AutomationEvent,
    },
}

impl AutomationTrigger {
    /// The first scheduled time after `after_ms`, for triggers that follow a clock.
    pub fn next_due(self, after_ms: u64) -> Option<u64> {
        match self {
            Self::Interval { every_minutes } => {
                Some(after_ms + u64::from(every_minutes) * MINUTE_MS)
            }
            Self::Daily { utc_minute } => {
                let today = after_ms - after_ms % DAY_MS + u64::from(utc_minute) * MINUTE_MS;
                Some(if today > after_ms {
                    today
                } else {
                    today + DAY_MS
                })
            }
            Self::Manual | Self::Event { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationDraft {
    /// Leave empty to create a new automation.
    #[serde(default)]
    pub id: Option<String>,
    pub project_id: String,
    pub name: String,
    pub enabled: bool,
    pub trigger: AutomationTrigger,
    pub plan: TaskPlanDraft,
    /// Wait for a person before each run starts.
    pub require_approval: bool,
    pub max_active_runs: u32,
    pub max_runs_per_day: u32,
}

impl AutomationDraft {
    pub fn validate(&self) -> Result<(), CoreError> {
        let invalid = |field: &str, message: &str| Err(CoreError::validation(Some(field), message));
        if self.project_id.trim().is_empty() {
            return invalid("project_id", "Choose a project.");
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 120 {
            return invalid("name", "The name must be between 1 and 120 characters.");
        }
        match self.trigger {
            AutomationTrigger::Interval { every_minutes }
                if !(MIN_INTERVAL_MINUTES..=MAX_INTERVAL_MINUTES).contains(&every_minutes) =>
            {
                return invalid(
                    "trigger",
                    "Run at most every 5 minutes and at least every 30 days.",
                );
            }
            AutomationTrigger::Daily { utc_minute } if utc_minute >= 1440 => {
                return invalid("trigger", "Choose a time within the day.");
            }
            _ => {}
        }
        if !(1..=10).contains(&self.max_active_runs) {
            return invalid("max_active_runs", "Allow between 1 and 10 runs at once.");
        }
        if !(1..=100).contains(&self.max_runs_per_day) {
            return invalid("max_runs_per_day", "Allow between 1 and 100 runs a day.");
        }
        self.plan.validate()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Automation {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub enabled: bool,
    pub trigger: AutomationTrigger,
    pub plan: TaskPlanDraft,
    pub require_approval: bool,
    pub max_active_runs: u32,
    pub max_runs_per_day: u32,
    pub next_due_at_ms: Option<u64>,
    /// Project events up to here were already considered.
    pub event_cursor: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomationRunStatus {
    AwaitingApproval,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationRun {
    pub id: String,
    pub automation_id: String,
    pub status: AutomationRunStatus,
    pub plan_task_id: Option<String>,
    /// Why a run was skipped or failed.
    pub note: Option<String>,
    pub created_at_ms: u64,
    pub finished_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectAutomationsSnapshot {
    pub automations: Vec<Automation>,
    pub runs: Vec<AutomationRun>,
}

/// Reads a routine schedule such as `30m`, `1h`, or `2d`.
pub fn parse_routine_interval_ms(schedule: &str) -> Option<u64> {
    let schedule = schedule.trim();
    let unit = schedule.chars().last()?;
    let minutes = match unit {
        'm' => 1,
        'h' => 60,
        'd' => 60 * 24,
        _ => return None,
    };
    let count: u64 = schedule[..schedule.len() - 1].trim().parse().ok()?;
    let total = count.checked_mul(minutes)?;
    (1..=u64::from(MAX_INTERVAL_MINUTES))
        .contains(&total)
        .then_some(total * MINUTE_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_find_the_next_time() {
        let daily = AutomationTrigger::Daily { utc_minute: 60 };
        assert_eq!(daily.next_due(0), Some(60 * MINUTE_MS));
        assert_eq!(
            daily.next_due(60 * MINUTE_MS),
            Some(DAY_MS + 60 * MINUTE_MS)
        );
        assert_eq!(parse_routine_interval_ms("1h"), Some(60 * MINUTE_MS));
        assert_eq!(parse_routine_interval_ms("é"), None);
        assert_eq!(parse_routine_interval_ms("0m"), None);
        assert_eq!(parse_routine_interval_ms("99999999999999999999d"), None);
    }
}
