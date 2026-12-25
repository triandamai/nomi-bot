//! Publishing, previewing, and installing shared crews.

use crate::NomiBotEngine;
use nomibot_core::*;
use nomibot_plugins::{ensure_publisher_id, publisher_id, sign_crew, verify_crew};
use nomibot_storage::{now_ms, StoredCrewPackage};
use std::collections::HashMap;

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) struct PublishRequest {
    pub project_id: String,
    pub slug: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub plan_task_ids: Vec<String>,
    pub based_on: Option<String>,
}

fn reference(stored: &StoredCrewPackage) -> CrewPackageRef {
    CrewPackageRef {
        publisher: stored.package.publisher.clone(),
        slug: stored.package.slug.clone(),
        version: stored.package.version.clone(),
        digest: stored.signed.digest.clone(),
    }
}

impl NomiBotEngine {
    pub(crate) fn publish_crew(
        &self,
        request: PublishRequest,
    ) -> Result<SignedCrewPackage, CoreError> {
        let mut roles = HashMap::new();
        let mut agents = Vec::new();
        for participant in self
            .storage
            .list_project_participants(&request.project_id)?
            .into_iter()
            .filter(|p| p.participant_kind == ParticipantKind::Agent)
        {
            let Some(agent) = self.storage.get_agent(&participant.participant_id)? else {
                continue;
            };
            // Only what describes the agent. Accounts, tools, memory, and permissions stay here.
            agents.push(PackagedAgent {
                role: participant.role.clone(),
                name: agent.name,
                title: agent.title,
                avatar_seed: participant.role.clone(),
                accent_color: agent.accent_color,
                instructions: agent.system_soul,
            });
            roles.insert(participant.participant_id, participant.role);
        }
        let plans = request
            .plan_task_ids
            .iter()
            .map(|id| self.package_plan(&request.project_id, id, &roles))
            .collect::<Result<Vec<_>, _>>()?;
        let publisher = ensure_publisher_id(self.secrets.as_ref())?;
        let package = CrewPackage {
            format: CREW_PACKAGE_FORMAT.into(),
            schema_version: CREW_PACKAGE_SCHEMA_VERSION,
            based_on: self.lineage(&request, &publisher)?,
            publisher,
            slug: request.slug,
            name: request.name,
            version: request.version,
            description: request.description,
            min_app_version: APP_VERSION.into(),
            agents,
            plans,
        };
        package.validate(APP_VERSION)?;
        let signed = sign_crew(&package, self.secrets.as_ref())?;
        self.storage
            .save_crew_package(&signed, &package, true, now_ms())?;
        self.crews_changed();
        Ok(signed)
    }

    /// Credits the package a crew came from, even when the publisher does not mention it.
    fn lineage(
        &self,
        request: &PublishRequest,
        publisher: &str,
    ) -> Result<Option<CrewPackageRef>, CoreError> {
        let digest = match &request.based_on {
            Some(digest) => digest.clone(),
            None => match self.storage.latest_crew_install(&request.project_id)? {
                Some(digest) => digest,
                None => return Ok(None),
            },
        };
        let source = reference(&self.find_crew_package(&digest)?);
        let next_version = source.publisher == publisher && source.slug == request.slug;
        Ok((!next_version).then_some(source))
    }

    fn package_plan(
        &self,
        project_id: &str,
        plan_id: &str,
        roles: &HashMap<String, String>,
    ) -> Result<PackagedPlan, CoreError> {
        let plan = self
            .storage
            .get_task(plan_id)?
            .filter(|task| task.project_id == project_id)
            .ok_or_else(|| CoreError::not_found("plan", plan_id, "Plan not found."))?;
        if !self.storage.is_task_plan(plan_id)? {
            return Err(CoreError::not_found("plan", plan_id, "Plan not found."));
        }
        let children = self.storage.list_task_children(plan_id)?;
        let keys: HashMap<&str, String> = children
            .iter()
            .enumerate()
            .map(|(index, task)| (task.id.as_str(), format!("step-{}", index + 1)))
            .collect();
        let steps = children
            .iter()
            .map(|task| {
                let deliverable =
                    self.storage
                        .get_task_deliverable(&task.id)?
                        .map(|saved| DeliverableSpec {
                            revises_step: saved
                                .revises_task_id
                                .and_then(|id| keys.get(id.as_str()).cloned()),
                            ..saved.spec
                        });
                Ok(PackagedStep {
                    key: keys[task.id.as_str()].clone(),
                    title: task.title.clone(),
                    description: task.description.clone(),
                    priority: task.priority,
                    role: task
                        .assignee
                        .as_ref()
                        .and_then(|a| roles.get(&a.participant_id).cloned()),
                    depends_on: self
                        .storage
                        .list_task_dependencies(&task.id)?
                        .iter()
                        .filter_map(|d| keys.get(d.depends_on_task_id.as_str()).cloned())
                        .collect(),
                    deliverable,
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?;
        Ok(PackagedPlan {
            title: plan.title,
            description: plan.description,
            steps,
        })
    }

    fn crews_changed(&self) {
        self.emit_event(DomainEvent::PluginsChanged {
            area: "crews".into(),
        });
    }

    fn find_crew_package(&self, digest: &str) -> Result<StoredCrewPackage, CoreError> {
        self.storage
            .list_crew_packages()?
            .into_iter()
            .find(|stored| stored.signed.digest == digest)
            .ok_or_else(|| CoreError::not_found("crew package", digest, "Crew package not found."))
    }

    pub(crate) fn preview_crew(&self, text: &str) -> Result<CrewPackagePreview, CoreError> {
        let (signed, package) = verify_crew(text, APP_VERSION)?;
        self.describe(signed.digest, package)
    }

    pub(crate) fn saved_crew_preview(&self, digest: &str) -> Result<CrewPackagePreview, CoreError> {
        let stored = self.find_crew_package(digest)?;
        self.describe(stored.signed.digest, stored.package)
    }

    fn describe(
        &self,
        digest: String,
        package: CrewPackage,
    ) -> Result<CrewPackagePreview, CoreError> {
        let name_used_by_another_publisher =
            self.storage.list_crew_packages()?.iter().any(|known| {
                known.package.publisher != package.publisher
                    && (known.package.slug == package.slug
                        || known.package.name.eq_ignore_ascii_case(&package.name))
            });
        Ok(CrewPackagePreview {
            digest,
            is_mine: publisher_id(self.secrets.as_ref()).as_ref() == Some(&package.publisher),
            name_used_by_another_publisher,
            package,
        })
    }

    pub(crate) fn import_crew(&self, text: &str) -> Result<String, CoreError> {
        let (signed, package) = verify_crew(text, APP_VERSION)?;
        self.storage
            .save_crew_package(&signed, &package, false, now_ms())?;
        self.crews_changed();
        Ok(signed.digest)
    }

    pub(crate) fn crew_catalog(
        &self,
        search: Option<&str>,
    ) -> Result<CrewCatalogSnapshot, CoreError> {
        let wanted = search.unwrap_or("").trim().to_lowercase();
        let mine = publisher_id(self.secrets.as_ref());
        Ok(CrewCatalogSnapshot {
            entries: self
                .storage
                .list_crew_packages()?
                .into_iter()
                .filter(|stored| {
                    let package = &stored.package;
                    wanted.is_empty()
                        || [&package.slug, &package.name, &package.description]
                            .iter()
                            .any(|text| text.to_lowercase().contains(&wanted))
                })
                .map(|stored| CrewCatalogEntry {
                    digest: stored.signed.digest,
                    is_mine: mine.as_ref() == Some(&stored.package.publisher),
                    publisher: stored.package.publisher,
                    slug: stored.package.slug,
                    name: stored.package.name,
                    version: stored.package.version,
                    description: stored.package.description,
                    based_on: stored.package.based_on,
                    installed_project_ids: stored.installed_project_ids,
                })
                .collect(),
        })
    }

    /// Installs exactly the package that was previewed. Its plans wait for a person to start them.
    pub(crate) fn install_crew_package(
        &self,
        digest: &str,
        project_id: &str,
    ) -> Result<(), CoreError> {
        let stored = self.find_crew_package(digest)?;
        // Saved long ago or not, check it again before anything is created.
        let text = serde_json::to_string(&stored.signed)
            .map_err(|_| CoreError::runtime("Could not read the package.", false))?;
        let (_, package) = verify_crew(&text, APP_VERSION)?;
        if self.storage.get_project(project_id)?.is_none() {
            return Err(CoreError::not_found(
                "project",
                project_id,
                "Project not found.",
            ));
        }
        let source = |role: &str| format!("package/{}/{}/{role}", package.publisher, package.slug);
        let mut crew = self.project_crew(project_id)?;
        let mut existing = HashMap::new();
        for agent in &package.agents {
            let Some(id) = crew.get(&agent.role) else {
                continue;
            };
            let profile = self.storage.get_agent(id)?;
            match profile {
                Some(profile) if profile.base_soul_id == Some(source(&agent.role)) => {
                    existing.insert(agent.role.clone(), profile);
                }
                _ => {
                    return Err(CoreError::conflict(
                        format!(
                            "This project already has a {}. Install the crew in another project.",
                            agent.role
                        ),
                        None,
                    ))
                }
            }
        }
        let agents = self.storage.list_agents()?;
        let host = agents.iter().find(|a| a.pinned).or(agents.first());
        for agent in &package.agents {
            if let Some(mut profile) = existing.remove(&agent.role) {
                profile.name = agent.name.clone();
                profile.title = agent.title.clone();
                profile.accent_color = agent.accent_color.clone();
                profile.system_soul = agent.instructions.clone();
                profile.updated_at_ms = now_ms();
                self.storage.upsert_agent(&profile)?;
                self.emit_event(DomainEvent::AgentUpdated {
                    agent_id: profile.id,
                });
                continue;
            }
            let id = self.create_crew_agent(agent, source(&agent.role), host)?;
            let (_, event) =
                self.storage
                    .add_project_agent(project_id, &id, &agent.role, now_ms())?;
            self.publish_event(event);
            crew.insert(agent.role.clone(), id);
        }
        for plan in &package.plans {
            let draft = plan.to_draft(|role| {
                crew.get(role).map(|id| TaskAssignee {
                    participant_id: id.clone(),
                    participant_kind: ParticipantKind::Agent,
                })
            });
            self.save_plan(project_id, draft)?;
        }
        self.storage
            .record_crew_install(project_id, digest, now_ms())?;
        self.crews_changed();
        Ok(())
    }
}
