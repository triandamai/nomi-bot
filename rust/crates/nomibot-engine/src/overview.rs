//! Organization overview, plan inspection, and plain-language assignment.

use crate::NomiBotEngine;
use nomibot_core::*;
use std::collections::{BTreeMap, HashMap};

const RECENT_EVENTS: u64 = 1_000;
const RECENT_ITEMS: usize = 30;

fn short_title(instruction: &str) -> String {
    let line = instruction.trim().lines().next().unwrap_or_default();
    line.chars().take(80).collect()
}

fn one_step_plan(agent_id: &str, instruction: &str) -> TaskPlanDraft {
    let title = short_title(instruction);
    TaskPlanDraft {
        title: title.clone(),
        description: instruction.to_owned(),
        steps: vec![TaskPlanStep {
            key: "do".into(),
            title,
            description: instruction.to_owned(),
            priority: TaskPriority::Normal,
            assignee: Some(TaskAssignee {
                participant_id: agent_id.to_owned(),
                participant_kind: ParticipantKind::Agent,
            }),
            depends_on: vec![],
            deliverable: None,
        }],
    }
}

impl NomiBotEngine {
    pub(crate) fn organization_overview(
        &self,
        organization_id: &str,
    ) -> Result<OrganizationOverview, CoreError> {
        if !self
            .storage
            .list_organizations()?
            .iter()
            .any(|o| o.id == organization_id)
        {
            return Err(CoreError::not_found(
                "organization",
                organization_id,
                "Organization not found.",
            ));
        }
        let owner = self.storage.local_actor_id()?;
        let mut projects = Vec::new();
        let mut artifacts = Vec::new();
        let mut tasks: HashMap<String, Task> = HashMap::new();
        let mut memberships: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for project in self.storage.list_projects(organization_id)? {
            let all = self.storage.list_tasks(&project.id)?;
            let parents: Vec<&str> = all
                .iter()
                .filter_map(|t| t.parent_task_id.as_deref())
                .collect();
            let count = |status: TaskStatus| {
                all.iter()
                    .filter(|t| !parents.contains(&t.id.as_str()) && t.status == status)
                    .count() as u32
            };
            let total_steps = all
                .iter()
                .filter(|t| !parents.contains(&t.id.as_str()))
                .count() as u32;
            let mut plans: Vec<Task> = all
                .iter()
                .filter(|t| t.parent_task_id.is_none())
                .cloned()
                .collect();
            plans.sort_by_key(|t| std::cmp::Reverse(t.created_at_ms));
            for participant in self.storage.list_project_participants(&project.id)? {
                if participant.participant_kind == ParticipantKind::Agent {
                    memberships
                        .entry(participant.participant_id)
                        .or_default()
                        .push(project.id.clone());
                } else if Some(&participant.participant_id) == owner.as_ref() {
                    artifacts.extend(self.storage.list_project_artifacts(
                        &project.id,
                        &participant.participant_id,
                        ParticipantKind::OrganizationMember,
                    )?);
                }
            }
            projects.push(ProjectProgress {
                total_steps,
                finished_steps: count(TaskStatus::Succeeded),
                running_steps: count(TaskStatus::InProgress),
                failed_steps: count(TaskStatus::Failed),
                plans,
                project,
            });
            tasks.extend(all.into_iter().map(|t| (t.id.clone(), t)));
        }
        artifacts.sort_by_key(|a| std::cmp::Reverse(a.updated_at_ms));

        let mut crew = Vec::new();
        for (agent_id, project_ids) in memberships {
            let Some(agent) = self.storage.get_agent(&agent_id)? else {
                continue;
            };
            crew.push(CrewActivity {
                current_task: tasks
                    .values()
                    .find(|t| {
                        t.status == TaskStatus::InProgress
                            && t.assignee
                                .as_ref()
                                .is_some_and(|a| a.participant_id == agent_id)
                    })
                    .map(|t| t.title.clone()),
                agent_id,
                name: agent.name,
                title: agent.title,
                project_ids,
            });
        }
        let activity = self.recent_activity(&tasks, &artifacts)?;
        artifacts.truncate(RECENT_ITEMS);
        Ok(OrganizationOverview {
            decisions: self.storage.pending_decisions(organization_id)?,
            projects,
            crew,
            activity,
            artifacts,
        })
    }

    fn recent_activity(
        &self,
        tasks: &HashMap<String, Task>,
        artifacts: &[Artifact],
    ) -> Result<Vec<ActivityItem>, CoreError> {
        let from = self.storage.latest_seq()?.saturating_sub(RECENT_EVENTS);
        let events = self.storage.events_after(from, RECENT_EVENTS as u32)?;
        let artifact = |id: &str| artifacts.iter().find(|a| a.id == id);
        Ok(events
            .into_iter()
            .rev()
            .filter_map(|envelope| {
                let (project_id, text) = match envelope.event {
                    DomainEvent::TaskStatusChanged { task_id, to, .. } => {
                        let task = tasks.get(&task_id)?;
                        let what = match to {
                            TaskStatus::Pending => return None,
                            TaskStatus::InProgress => "started",
                            TaskStatus::Succeeded => "finished",
                            TaskStatus::Failed => "could not finish",
                            TaskStatus::Cancelled => "was cancelled",
                        };
                        (task.project_id.clone(), format!("{} {what}", task.title))
                    }
                    DomainEvent::ArtifactVersionCreated {
                        artifact_id,
                        version,
                        ..
                    } => {
                        let artifact = artifact(&artifact_id)?;
                        (
                            artifact.project_id.clone(),
                            format!("{} version {version} saved", artifact.title),
                        )
                    }
                    DomainEvent::ArtifactApprovalResolved {
                        artifact_id,
                        decision,
                        ..
                    } => {
                        let artifact = artifact(&artifact_id)?;
                        let what = match decision {
                            ArtifactApprovalDecision::Approve => "approved",
                            ArtifactApprovalDecision::Reject => "declined",
                        };
                        (
                            artifact.project_id.clone(),
                            format!("{} {what}", artifact.title),
                        )
                    }
                    _ => return None,
                };
                Some(ActivityItem {
                    at_ms: envelope.timestamp_ms,
                    project_id,
                    text,
                })
            })
            .take(RECENT_ITEMS)
            .collect())
    }

    pub(crate) fn plan_detail(&self, task_id: &str) -> Result<PlanDetail, CoreError> {
        let plan = self
            .storage
            .get_task(task_id)?
            .ok_or_else(|| CoreError::not_found("task", task_id, "Task not found."))?;
        let mut tasks = self.storage.list_task_children(task_id)?;
        if tasks.is_empty() {
            // A standalone task is its own single step.
            tasks.push(plan.clone());
        }
        let steps = tasks
            .into_iter()
            .map(|task| {
                let problem = if task.status == TaskStatus::Failed {
                    self.storage
                        .list_messages(
                            &format!("task-{}", task.id),
                            &format!("task-thread-{}", task.id),
                            20,
                        )?
                        .into_iter()
                        .rev()
                        .find(|m| m.role == MessageRole::System)
                        .map(|m| m.text)
                } else {
                    None
                };
                Ok(PlanStepView {
                    depends_on: self
                        .storage
                        .list_task_dependencies(&task.id)?
                        .into_iter()
                        .map(|d| d.depends_on_task_id)
                        .collect(),
                    attempts: self
                        .storage
                        .list_execution_attempts(&task.id)?
                        .into_iter()
                        .map(Into::into)
                        .collect(),
                    result: self.task_result(&task.id)?,
                    problem,
                    deliverable: self.storage.get_task_deliverable(&task.id)?,
                    task,
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?;
        Ok(PlanDetail { plan, steps })
    }

    /// The usual steps for a project's type: build, test, and check for code, or a first file for
    /// a creative project that has none yet.
    fn kind_plan(
        &self,
        project_id: &str,
        title: &str,
        instruction: &str,
    ) -> Result<Option<TaskPlanDraft>, CoreError> {
        let Some(kind) = self.storage.get_project(project_id)?.and_then(|p| p.kind) else {
            return Ok(None);
        };
        let crew = self.project_crew(project_id)?;
        let file = match kind {
            ProjectKind::Presentation => ArtifactKind::Presentation,
            ProjectKind::Video => ArtifactKind::Video,
            ProjectKind::Design => ArtifactKind::Image,
            ProjectKind::Document => ArtifactKind::Document,
            _ => {
                let mut plan = TaskPlanDraft {
                    title: title.into(),
                    description: instruction.into(),
                    steps: Vec::new(),
                };
                for (role, step, how) in [
                    ("engineer", "Build it", "Make the change in the project folder. Say in plain words what you made and how to try it."),
                    ("qa-engineer", "Test it", "Try what was built and run its tests. Fix small problems, and list anything that still fails."),
                    ("reviewer", "Check it", "Read the changes. Say whether they do what was asked and what still needs a person."),
                ] {
                    let Some(agent_id) = crew.get(role) else {
                        continue;
                    };
                    plan.steps.push(TaskPlanStep {
                        key: role.into(),
                        title: step.into(),
                        description: format!("{instruction}\n\n{how}"),
                        priority: TaskPriority::Normal,
                        assignee: Some(TaskAssignee {
                            participant_id: agent_id.clone(),
                            participant_kind: ParticipantKind::Agent,
                        }),
                        depends_on: plan.steps.last().map(|s| s.key.clone()).into_iter().collect(),
                        deliverable: None,
                    });
                }
                return Ok((!plan.steps.is_empty()).then_some(plan));
            }
        };
        if !crew.contains_key("creative-director") {
            return Ok(None);
        }
        let owner = self.storage.local_actor_id()?.unwrap_or_default();
        let member = ParticipantKind::OrganizationMember;
        let made = self
            .storage
            .list_project_artifacts(project_id, &owner, member)?
            .into_iter()
            .filter(|artifact| artifact.kind == file)
            .max_by_key(|artifact| artifact.updated_at_ms);
        let Some(made) = made else {
            return self
                .studio_plan(project_id, file, title, instruction)
                .map(Some);
        };
        // Naming another kind of file asks for a new one. Anything else is about this one.
        if requested_kind(instruction).is_some_and(|kind| kind != file) {
            return Ok(None);
        }
        let (_, plan) = self.revision_plan(&made.id, &owner, member, instruction)?;
        Ok(Some(plan))
    }

    /// Turns a plain request into a plan: a named agent first, then what the project's type calls
    /// for, then a Studio production, then the project's main agent.
    pub(crate) fn assignment_plan(
        &self,
        project_id: &str,
        instruction: &str,
    ) -> Result<TaskPlanDraft, CoreError> {
        let mut agents = Vec::new();
        for participant in self.storage.list_project_participants(project_id)? {
            if participant.participant_kind == ParticipantKind::Agent {
                if let Some(agent) = self.storage.get_agent(&participant.participant_id)? {
                    agents.push((participant.role, agent));
                }
            }
        }
        let title = short_title(instruction);
        let lower = instruction.to_lowercase();
        let named = agents
            .iter()
            .filter(|(role, agent)| {
                lower.contains(&format!("@{}", agent.name.to_lowercase()))
                    || lower.contains(&format!("@{}", role.to_lowercase()))
            })
            // "@Video Producer" must not go to an agent called "Video".
            .max_by_key(|(_, agent)| agent.name.len());
        if named.is_none() {
            if let Some(plan) = self.kind_plan(project_id, &title, instruction)? {
                return Ok(plan);
            }
            if let Some(kind) = requested_kind(instruction) {
                let has_studio = agents.iter().any(|(role, _)| role == "creative-director");
                if has_studio {
                    return self.studio_plan(project_id, kind, &title, instruction);
                }
            }
        }
        let (_, agent) = named
            .or_else(|| agents.iter().find(|(_, agent)| agent.pinned))
            .or_else(|| agents.first())
            .ok_or_else(|| {
                CoreError::validation(
                    Some("project_id"),
                    "Add at least one crew member to this project first.",
                )
            })?;
        Ok(one_step_plan(&agent.id, instruction))
    }

    /// Work for the one crew member a person chose. Only the project's own crew can be asked.
    pub(crate) fn question_plan(
        &self,
        project_id: &str,
        agent_id: &str,
        instruction: &str,
    ) -> Result<TaskPlanDraft, CoreError> {
        let crew = self.storage.list_project_participants(project_id)?;
        let joined = crew.iter().any(|p| {
            p.participant_kind == ParticipantKind::Agent && p.participant_id == agent_id
        });
        if !joined {
            return Err(CoreError::validation(
                Some("agent_id"),
                "That crew member is not in this project.",
            ));
        }
        Ok(one_step_plan(agent_id, instruction))
    }
}
