//! The file format for sharing a crew. Everything in a package is untrusted until a person
//! has previewed it, and the format has no place for accounts, memory, tools, or permissions.

use crate::command::{MAX_TASK_DESCRIPTION_LEN, MAX_TASK_TITLE_LEN};
use crate::error::CoreError;
use crate::model::TaskPriority;
use crate::plan::{DeliverableSpec, TaskPlanDraft, TaskPlanStep};
use crate::plugin_manifest::{contains_probable_secret, is_valid_slug};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const CREW_PACKAGE_FORMAT: &str = "nomi.crew";
pub const CREW_PACKAGE_SCHEMA_VERSION: u32 = 1;
pub const MAX_CREW_PACKAGE_BYTES: usize = 1024 * 1024;
const MAX_PACKAGE_AGENTS: usize = 30;
const MAX_PACKAGE_PLANS: usize = 20;
const MAX_INSTRUCTIONS: usize = 20_000;

/// Identifies one exact package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrewPackageRef {
    pub publisher: String,
    pub slug: String,
    pub version: String,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackagedAgent {
    pub role: String,
    pub name: String,
    pub title: String,
    pub avatar_seed: String,
    pub accent_color: String,
    pub instructions: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackagedStep {
    pub key: String,
    pub title: String,
    pub description: String,
    pub priority: TaskPriority,
    /// The packaged agent that does this step. Empty means a person assigns it later.
    pub role: Option<String>,
    pub depends_on: Vec<String>,
    pub deliverable: Option<DeliverableSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackagedPlan {
    pub title: String,
    pub description: String,
    pub steps: Vec<PackagedStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrewPackage {
    pub format: String,
    pub schema_version: u32,
    pub publisher: String,
    pub slug: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub min_app_version: String,
    pub agents: Vec<PackagedAgent>,
    pub plans: Vec<PackagedPlan>,
    /// The package this one was remixed from.
    pub based_on: Option<CrewPackageRef>,
}

/// What people share. `manifest` stays the exact text that was signed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedCrewPackage {
    pub manifest: String,
    pub digest: String,
    pub publisher: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewCatalogEntry {
    pub digest: String,
    pub publisher: String,
    pub slug: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub is_mine: bool,
    pub based_on: Option<CrewPackageRef>,
    pub installed_project_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewCatalogSnapshot {
    pub entries: Vec<CrewCatalogEntry>,
}

/// Everything a person needs to see before installing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewPackagePreview {
    pub digest: String,
    pub package: CrewPackage,
    pub is_mine: bool,
    /// Another publisher already uses this package name in the local catalog.
    pub name_used_by_another_publisher: bool,
}

/// Parses `major.minor.patch`.
pub fn parse_version(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version.split('.').map(|part| {
        let canonical = !part.is_empty()
            && part.bytes().all(|b| b.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'));
        canonical.then(|| part.parse().ok()).flatten()
    });
    let parsed = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(parsed)
}

/// Characters that make text look different from what an agent reads.
fn has_hidden_text(text: &str) -> bool {
    text.chars().any(|c| {
        (c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            || matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
    })
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::validation(Some("package"), message)
}

fn check(label: &str, text: &str, max: usize, required: bool) -> Result<(), CoreError> {
    if required && text.trim().is_empty() {
        return Err(invalid(format!("{label} is missing.")));
    }
    if text.chars().count() > max {
        return Err(invalid(format!("{label} is longer than {max} characters.")));
    }
    if has_hidden_text(text) {
        return Err(invalid(format!("{label} contains hidden characters.")));
    }
    if contains_probable_secret(text) {
        return Err(invalid(format!(
            "{label} looks like it contains a secret key."
        )));
    }
    Ok(())
}

#[derive(Deserialize)]
struct Header {
    format: String,
    schema_version: u32,
}

impl CrewPackage {
    pub fn parse(manifest: &str, app_version: &str) -> Result<Self, CoreError> {
        if manifest.len() > MAX_CREW_PACKAGE_BYTES {
            return Err(invalid("This package is too large."));
        }
        // Read the version first, so a newer format gets a useful message.
        let header: Header =
            serde_json::from_str(manifest).map_err(|_| invalid("This is not a crew package."))?;
        if header.format != CREW_PACKAGE_FORMAT {
            return Err(invalid("This is not a crew package."));
        }
        if header.schema_version > CREW_PACKAGE_SCHEMA_VERSION {
            return Err(invalid(
                "This package was made with a newer version of Nomi. Update to install it.",
            ));
        }
        let package: Self = serde_json::from_str(manifest)
            .map_err(|_| invalid("This package has missing or unsupported fields."))?;
        package.validate(app_version)?;
        Ok(package)
    }

    pub fn validate(&self, app_version: &str) -> Result<(), CoreError> {
        if self.format != CREW_PACKAGE_FORMAT || self.schema_version != CREW_PACKAGE_SCHEMA_VERSION
        {
            return Err(invalid("This package uses an unsupported format."));
        }
        if !is_valid_slug(&self.slug) {
            return Err(invalid(
                "Use lowercase letters, numbers, and dashes for the package ID.",
            ));
        }
        if parse_version(&self.version).is_none() {
            return Err(invalid("Use a version such as 1.0.0."));
        }
        let Some(needed) = parse_version(&self.min_app_version) else {
            return Err(invalid("The required Nomi version is not readable."));
        };
        if parse_version(app_version).is_none_or(|current| current < needed) {
            return Err(invalid(format!(
                "This package needs Nomi {} or newer.",
                self.min_app_version
            )));
        }
        check("The package name", &self.name, 80, true)?;
        check("The package description", &self.description, 2_000, false)?;
        if self.agents.is_empty() || self.agents.len() > MAX_PACKAGE_AGENTS {
            return Err(invalid(format!(
                "A package needs between 1 and {MAX_PACKAGE_AGENTS} agents."
            )));
        }
        let mut roles = HashSet::new();
        for agent in &self.agents {
            check("An agent role", &agent.role, 80, true)?;
            check("An agent name", &agent.name, 64, true)?;
            check("An agent title", &agent.title, 120, false)?;
            check("An agent avatar", &agent.avatar_seed, 120, false)?;
            check(
                "Agent instructions",
                &agent.instructions,
                MAX_INSTRUCTIONS,
                true,
            )?;
            let color = agent.accent_color.strip_prefix('#').unwrap_or("");
            if color.len() != 6 || !color.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(invalid("An agent color is not valid."));
            }
            if !roles.insert(agent.role.as_str()) {
                return Err(invalid(format!(
                    "Two agents share the role {}.",
                    agent.role
                )));
            }
        }
        if self.plans.len() > MAX_PACKAGE_PLANS {
            return Err(invalid(format!(
                "A package can have {MAX_PACKAGE_PLANS} plans."
            )));
        }
        for plan in &self.plans {
            check("A plan title", &plan.title, MAX_TASK_TITLE_LEN, true)?;
            check(
                "A plan description",
                &plan.description,
                MAX_TASK_DESCRIPTION_LEN,
                false,
            )?;
            for step in &plan.steps {
                check("A step title", &step.title, MAX_TASK_TITLE_LEN, true)?;
                check(
                    "A step description",
                    &step.description,
                    MAX_TASK_DESCRIPTION_LEN,
                    false,
                )?;
                if step
                    .role
                    .as_deref()
                    .is_some_and(|role| !roles.contains(role))
                {
                    return Err(invalid("A plan step names an agent that is not included."));
                }
                if let Some(deliverable) = &step.deliverable {
                    check("A deliverable title", &deliverable.title, 200, true)?;
                    if deliverable.revises_artifact_id.is_some() {
                        return Err(invalid("A shared plan cannot change an existing artifact."));
                    }
                }
            }
            plan.to_draft(|_| None).validate()?;
        }
        Ok(())
    }
}

impl PackagedPlan {
    /// Turns the packaged plan into a real one, asking `assign` who fills each role.
    pub fn to_draft(
        &self,
        assign: impl Fn(&str) -> Option<crate::model::TaskAssignee>,
    ) -> TaskPlanDraft {
        TaskPlanDraft {
            title: self.title.clone(),
            description: self.description.clone(),
            steps: self
                .steps
                .iter()
                .map(|step| TaskPlanStep {
                    key: step.key.clone(),
                    title: step.title.clone(),
                    description: step.description.clone(),
                    priority: step.priority,
                    assignee: step.role.as_deref().and_then(&assign),
                    depends_on: step.depends_on.clone(),
                    deliverable: step.deliverable.clone(),
                })
                .collect(),
        }
    }
}
