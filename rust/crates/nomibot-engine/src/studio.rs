//! The Studio crew and the plans that take a brief to a reviewed deliverable.

use crate::NomiBotEngine;
use nomibot_core::*;
use nomibot_storage::now_ms;
use std::collections::HashMap;

/// A ready-made specialist. Holds no credentials, memory, or permissions.
pub(crate) struct CrewTemplate {
    pub slug: &'static str,
    pub name: &'static str,
    pub color: &'static str,
    pub soul: &'static str,
}

impl CrewTemplate {
    fn agent(&self) -> PackagedAgent {
        PackagedAgent {
            role: self.slug.into(),
            name: self.name.into(),
            title: self.name.into(),
            avatar_seed: self.slug.into(),
            accent_color: self.color.into(),
            instructions: self.soul.into(),
        }
    }
}

pub(crate) const STUDIO_CREW: [CrewTemplate; 8] = [
    CrewTemplate { slug: "creative-director", name: "Creative Director", color: "#7C3AED", soul: "You are a creative director. Turn a brief into one clear direction: audience, message, tone, and what to avoid. Decide, then explain briefly." },
    CrewTemplate { slug: "presentation-designer", name: "Presentation Designer", color: "#2563EB", soul: "You are a presentation designer. Give each slide one idea, a headline that states the point, and few words. Build a clear story from first slide to last." },
    CrewTemplate { slug: "visual-designer", name: "Visual Designer", color: "#DB2777", soul: "You are a visual designer. Describe images precisely: subject, composition, style, light, and color. Keep a set of images consistent." },
    CrewTemplate { slug: "video-producer", name: "Video Producer", color: "#DC2626", soul: "You are a video producer. Keep scenes, narration, and pacing working together, and keep the result short." },
    CrewTemplate { slug: "scriptwriter", name: "Scriptwriter", color: "#EA580C", soul: "You are a scriptwriter. Write for the ear: short sentences, natural rhythm, and a strong opening line." },
    CrewTemplate { slug: "copywriter", name: "Copywriter", color: "#0D9488", soul: "You are a copywriter. Write plain, specific, persuasive copy. Never invent facts, quotes, or numbers." },
    CrewTemplate { slug: "editor", name: "Editor", color: "#4F46E5", soul: "You are an editor. Find what is unclear, unsupported, or unnecessary, and say exactly how to fix it." },
    CrewTemplate { slug: "reviewer", name: "Reviewer", color: "#475569", soul: "You are a reviewer. Check work against the brief and list only the changes that matter, most important first." },
];

const VIDEO_FRAMES: usize = 3;

impl NomiBotEngine {
    /// Adds template agents to a project. Projects in one organization share its agents, but
    /// nothing is shared between organizations, because agents carry memory.
    /// `catalog` keeps templates from different sources apart.
    pub(crate) fn install_crew(
        &self,
        project_id: &str,
        catalog: &str,
        templates: &[CrewTemplate],
    ) -> Result<(), CoreError> {
        let joined: Vec<String> = self
            .storage
            .list_project_participants(project_id)?
            .into_iter()
            .filter(|p| p.participant_kind == ParticipantKind::Agent)
            .map(|p| p.role)
            .collect();
        let project = self
            .storage
            .get_project(project_id)?
            .ok_or_else(|| CoreError::not_found("project", project_id, "Project not found."))?;
        let colleagues = self
            .storage
            .organization_agent_ids(&project.organization_id)?;
        let agents = self.storage.list_agents()?;
        let host = agents.iter().find(|a| a.pinned).or(agents.first());
        for template in templates {
            if joined.iter().any(|role| role == template.slug) {
                continue;
            }
            let source = format!("{catalog}/{}", template.slug);
            let agent_id = match agents
                .iter()
                .find(|a| a.base_soul_id.as_deref() == Some(&source) && colleagues.contains(&a.id))
            {
                Some(agent) => agent.id.clone(),
                None => self.create_crew_agent(&template.agent(), source, host)?,
            };
            let (_, event) =
                self.storage
                    .add_project_agent(project_id, &agent_id, template.slug, now_ms())?;
            self.publish_event(event);
        }
        Ok(())
    }

    pub(crate) fn create_crew_agent(
        &self,
        template: &PackagedAgent,
        source: String,
        host: Option<&AgentProfile>,
    ) -> Result<String, CoreError> {
        let id = uuid::Uuid::new_v4().to_string();
        let workspace = self.config.data_dir.join("workspaces").join(&id);
        std::fs::create_dir_all(&workspace)
            .map_err(|_| CoreError::runtime("Could not create an agent workspace.", false))?;
        let now = now_ms();
        self.storage.upsert_agent(&AgentProfile {
            id: id.clone(),
            name: template.name.clone(),
            title: template.title.clone(),
            avatar_seed: template.avatar_seed.clone(),
            accent_color: template.accent_color.clone(),
            system_soul: template.instructions.clone(),
            base_soul_id: Some(source),
            workspace_dir: workspace.to_string_lossy().into_owned(),
            // Use whichever model the person already set up for their main agent.
            runtime_kind: host.map_or(AgentRuntimeKind::Native, |a| a.runtime_kind),
            acp_flavor: host.and_then(|a| a.acp_flavor),
            acp_command: host.and_then(|a| a.acp_command.clone()),
            provider_id: host.map_or_else(|| "ollama".into(), |a| a.provider_id.clone()),
            model_id: host.map_or_else(|| "llama3.2".into(), |a| a.model_id.clone()),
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
        self.emit_event(DomainEvent::AgentCreated {
            agent_id: id.clone(),
            name: template.name.clone(),
        });
        Ok(id)
    }

    pub(crate) fn install_studio_crew(&self, project_id: &str) -> Result<(), CoreError> {
        self.install_crew(project_id, "studio", &STUDIO_CREW)
    }

    pub(crate) fn install_reviewer(&self, project_id: &str) -> Result<(), CoreError> {
        for template in STUDIO_CREW.iter().filter(|t| t.slug == "reviewer") {
            self.install_crew(project_id, "studio", std::slice::from_ref(template))?;
        }
        Ok(())
    }

    /// Project agents by role.
    pub(crate) fn project_crew(
        &self,
        project_id: &str,
    ) -> Result<HashMap<String, String>, CoreError> {
        Ok(self
            .storage
            .list_project_participants(project_id)?
            .into_iter()
            .filter(|p| p.participant_kind == ParticipantKind::Agent)
            .map(|p| (p.role, p.participant_id))
            .collect())
    }

    pub(crate) fn plan_builder<'a>(
        &self,
        project_id: &str,
        title: &'a str,
        brief: &'a str,
    ) -> Result<PlanBuilder<'a>, CoreError> {
        Ok(PlanBuilder {
            crew: self.project_crew(project_id)?,
            title,
            brief,
            steps: Vec::new(),
        })
    }

    /// Finds missing accounts or tools before any agent starts spending.
    pub(crate) fn check_plan_can_run(&self, plan_id: &str) -> Result<(), CoreError> {
        for step in self.storage.list_task_children(plan_id)? {
            if let Some(deliverable) = self.storage.get_task_deliverable(&step.id)? {
                self.production_adapter(deliverable.spec.capability)?;
            }
        }
        Ok(())
    }

    /// Builds the plan for a production after checking that it can finish.
    pub(crate) fn studio_plan(
        &self,
        project_id: &str,
        kind: ArtifactKind,
        title: &str,
        brief: &str,
    ) -> Result<TaskPlanDraft, CoreError> {
        let plan = self.plan_builder(project_id, title, brief)?.build(kind)?;
        for deliverable in plan.steps.iter().filter_map(|s| s.deliverable.as_ref()) {
            self.production_adapter(deliverable.capability)?;
        }
        Ok(plan)
    }

    /// A one-step plan that turns feedback into a new version.
    pub(crate) fn revision_plan(
        &self,
        artifact_id: &str,
        participant_id: &str,
        participant_kind: ParticipantKind,
        feedback: &str,
    ) -> Result<(String, TaskPlanDraft), CoreError> {
        let missing = || CoreError::not_found("artifact", artifact_id, "Artifact not found.");
        let artifact = self
            .storage
            .get_artifact(artifact_id, participant_id, participant_kind)?
            .ok_or_else(missing)?;
        let participants = self
            .storage
            .list_project_participants(&artifact.project_id)?;
        let may_ask = participants.iter().any(|p| {
            p.participant_id == participant_id
                && p.participant_kind == participant_kind
                && role_allows(&p.role, participant_kind, ArtifactAction::RequestReview)
        });
        if !may_ask {
            return Err(CoreError::permission_denied(
                "Your role in this project does not allow that.",
            ));
        }
        let version = self
            .storage
            .get_artifact_version(
                artifact_id,
                artifact.current_version,
                participant_id,
                participant_kind,
            )?
            .ok_or_else(missing)?;
        let author = version.provenance.agent_id.unwrap_or(artifact.owner_id);
        if !participants
            .iter()
            .any(|p| p.participant_kind == ParticipantKind::Agent && p.participant_id == author)
        {
            return Err(CoreError::validation(
                Some("artifact_id"),
                "The agent that made this is no longer in the project.",
            ));
        }
        self.production_adapter(version.provenance.capability)?;
        let title: String = format!("Revise {}", artifact.title)
            .chars()
            .take(200)
            .collect();
        let plan = TaskPlanDraft {
            title: title.clone(),
            description: feedback.to_owned(),
            steps: vec![TaskPlanStep {
                key: "revise".into(),
                title,
                description: format!("Make these changes:\n{feedback}"),
                priority: TaskPriority::Normal,
                assignee: Some(TaskAssignee {
                    participant_id: author,
                    participant_kind: ParticipantKind::Agent,
                }),
                depends_on: vec![],
                deliverable: Some(DeliverableSpec {
                    kind: artifact.kind,
                    capability: version.provenance.capability,
                    title: artifact.title,
                    request_review: true,
                    revises_step: None,
                    revises_artifact_id: Some(artifact_id.to_owned()),
                }),
            }],
        };
        Ok((artifact.project_id, plan))
    }
}

pub(crate) struct PlanBuilder<'a> {
    crew: HashMap<String, String>,
    title: &'a str,
    brief: &'a str,
    steps: Vec<TaskPlanStep>,
}

impl PlanBuilder<'_> {
    pub(crate) fn step(
        &mut self,
        key: &str,
        role: &str,
        title: &str,
        instruction: &str,
        depends_on: &[&str],
        deliverable: Option<DeliverableSpec>,
    ) -> Result<(), CoreError> {
        let agent_id = self.crew.get(role).cloned().ok_or_else(|| {
            CoreError::validation(
                Some("project_id"),
                "Add the creative crew to this project first.",
            )
        })?;
        self.steps.push(TaskPlanStep {
            key: key.into(),
            title: title.into(),
            description: format!(
                "{instruction}\n\nBrief for \"{}\":\n{}",
                self.title, self.brief
            ),
            priority: TaskPriority::Normal,
            assignee: Some(TaskAssignee {
                participant_id: agent_id,
                participant_kind: ParticipantKind::Agent,
            }),
            depends_on: depends_on.iter().map(|key| key.to_string()).collect(),
            deliverable,
        });
        Ok(())
    }

    pub(crate) fn file(
        kind: ArtifactKind,
        capability: CapabilityId,
        title: String,
    ) -> DeliverableSpec {
        DeliverableSpec {
            kind,
            capability,
            title,
            request_review: false,
            revises_step: None,
            revises_artifact_id: None,
        }
    }

    pub(crate) fn build(mut self, kind: ArtifactKind) -> Result<TaskPlanDraft, CoreError> {
        self.step(
            "direction",
            "creative-director",
            "Set the direction",
            "Set the creative direction for this work.",
            &[],
            None,
        )?;
        match kind {
            ArtifactKind::Document => self.written(kind, CapabilityId::DocumentCreate, "copywriter", "editor", "Write the document.")?,
            ArtifactKind::SocialContent => self.written(kind, CapabilityId::DocumentCreate, "copywriter", "reviewer", "Write the social posts. Give each channel its own version.")?,
            ArtifactKind::Campaign => self.written(kind, CapabilityId::DocumentCreate, "copywriter", "reviewer", "Write the campaign: goal, audience, messages, channels, schedule, and copy for each asset.")?,
            ArtifactKind::Presentation => self.written(kind, CapabilityId::PresentationCreate, "presentation-designer", "reviewer", "Write the slides.")?,
            ArtifactKind::Image => {
                self.step("prompt", "visual-designer", "Draft the image prompt", "Draft the image prompt. Do not generate anything yet.", &["direction"], None)?;
                self.step("review", "reviewer", "Review the prompt", "Review the image prompt against the brief before money is spent on generating it.", &["prompt"], None)?;
                let mut image = Self::file(kind, CapabilityId::ImageGenerate, self.title.into());
                image.request_review = true;
                self.step("final", "visual-designer", "Generate the image", "Apply the review and write the final image prompt.", &["prompt", "review"], Some(image))?;
            }
            ArtifactKind::Audio => {
                self.step("script", "scriptwriter", "Draft the script", "Draft the narration.", &["direction"], None)?;
                self.step("review", "editor", "Review the script", "Review the narration before it is recorded.", &["script"], None)?;
                let mut audio = Self::file(kind, CapabilityId::AudioGenerate, self.title.into());
                audio.request_review = true;
                self.step("final", "scriptwriter", "Record the narration", "Apply the review and write the final narration.", &["script", "review"], Some(audio))?;
            }
            ArtifactKind::Video => {
                self.step("script", "scriptwriter", "Draft the script", &format!("Write a short video script with exactly {VIDEO_FRAMES} scenes. For each scene, give the narration and describe the picture."), &["direction"], None)?;
                self.step("review", "editor", "Review the script", "Review the video script before any media is generated.", &["script"], None)?;
                let mut parts = Vec::new();
                for scene in 1..=VIDEO_FRAMES {
                    let key = format!("frame-{scene}");
                    let frame = Self::file(ArtifactKind::Image, CapabilityId::ImageGenerate, format!("{} – scene {scene}", self.title));
                    self.step(&key, "visual-designer", &format!("Generate scene {scene}"), &format!("Write the image prompt for scene {scene}. Keep one style across all scenes."), &["script", "review"], Some(frame))?;
                    parts.push(key);
                }
                let narration = Self::file(ArtifactKind::Audio, CapabilityId::AudioGenerate, format!("{} – narration", self.title));
                self.step("narration", "scriptwriter", "Record the narration", "Write the final narration for all scenes, in order.", &["script", "review"], Some(narration))?;
                parts.push("narration".into());
                let mut video = Self::file(kind, CapabilityId::VideoGenerate, self.title.into());
                video.request_review = true;
                let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
                self.step("final", "video-producer", "Assemble the video", "Assemble the scenes and narration.", &parts, Some(video))?;
            }
            ArtifactKind::Code | ArtifactKind::Other => {
                return Err(CoreError::validation(
                    Some("kind"),
                    "Studio makes documents, presentations, images, audio, video, social posts, and campaigns.",
                ))
            }
        }
        Ok(self.finish())
    }

    pub(crate) fn finish(self) -> TaskPlanDraft {
        TaskPlanDraft {
            title: self.title.into(),
            description: self.brief.into(),
            steps: self.steps,
        }
    }

    fn written(
        &mut self,
        kind: ArtifactKind,
        capability: CapabilityId,
        author: &str,
        reviewer: &str,
        instruction: &str,
    ) -> Result<(), CoreError> {
        let draft = Self::file(kind, capability, self.title.into());
        let mut finished = draft.clone();
        finished.revises_step = Some("draft".into());
        finished.request_review = true;
        self.step(
            "draft",
            author,
            "Write the draft",
            instruction,
            &["direction"],
            Some(draft),
        )?;
        self.step(
            "review",
            reviewer,
            "Review the draft",
            "Review the draft against the brief. List the changes to make.",
            &["draft"],
            None,
        )?;
        self.step(
            "final",
            author,
            "Finish the work",
            "Apply the review and deliver the final version.",
            &["direction", "draft", "review"],
            Some(finished),
        )
    }
}
