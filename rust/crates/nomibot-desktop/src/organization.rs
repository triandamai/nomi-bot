//! What the Projects and Discover pages show and do. Every rule lives in the engine; this keeps
//! the current selection and turns results into words.

use crate::profile::current_time_ms;
use crate::projects::ProjectGroup;
use crate::state::{DesktopAppState, NavPage};
use gpui::{Image, ImageFormat};
use nomibot_core::*;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

/// Room for the largest package once it is wrapped and escaped as JSON.
pub const MAX_CREW_FILE_BYTES: u64 = 4 * MAX_CREW_PACKAGE_BYTES as u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrganizationTab {
    #[default]
    Overview,
    Work,
    Crew,
    Studio,
    Automations,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrganizationDialog {
    NewOrganization,
    RemoveOrganization,
    RequestChanges { artifact_id: String },
    ShareCrew,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatEvery {
    Day,
    Week,
}

pub struct OpenArtifact {
    pub artifact: Artifact,
    pub preview: ArtifactPreview,
    pub image: Option<Arc<Image>>,
    /// Filled for a presentation.
    pub slides: Vec<Vec<SlidePart>>,
    pub slide: usize,
}

impl OpenArtifact {
    pub fn is_playable(&self) -> bool {
        matches!(
            self.preview.media_type.as_str(),
            "video/mp4" | "audio/mpeg" | "audio/wav"
        )
    }
}

pub struct CrewFilePreview {
    pub preview: CrewPackagePreview,
    /// The file itself, until it is saved to the catalog.
    file: Option<String>,
}

#[derive(Default)]
pub struct OrganizationState {
    pub tab: OrganizationTab,
    pub organizations: Vec<Organization>,
    pub selected_id: Option<String>,
    pub overview: Option<OrganizationOverview>,
    pub project_id: Option<String>,
    /// Shows one kind of project. Without it, every group is listed.
    pub project_group: Option<ProjectGroup>,
    pub plan: Option<PlanDetail>,
    pub artifact: Option<OpenArtifact>,
    pub studio: Option<StudioStatusSnapshot>,
    /// Whether the selected project has the Studio crew.
    pub has_studio_crew: bool,
    pub studio_kind: Option<ArtifactKind>,
    pub automations: Option<ProjectAutomationsSnapshot>,
    pub catalog: Vec<CrewCatalogEntry>,
    pub catalog_search: String,
    pub crew_preview: Option<CrewFilePreview>,
    pub dialog: Option<OrganizationDialog>,
    /// Why the page could not load.
    pub error: Option<String>,
}

macro_rules! snapshot {
    ($app:expr, $query:expr, $kind:ident) => {
        $app.engine
            .query_snapshot($query)
            .and_then(|r| match r.data {
                SnapshotData::$kind(data) => Ok(data),
                _ => Err(CoreError::runtime("Could not load this page.", true)),
            })
    };
}

pub(crate) use snapshot;

impl DesktopAppState {
    pub fn open_organization(&mut self, tab: OrganizationTab) {
        self.active_page = NavPage::Organization;
        self.organization.artifact = None;
        self.organization.crew_preview = None;
        self.organization.tab = tab;
        self.refresh_organization();
    }

    /// Reloads Projects or Discover. Does nothing while another page is open.
    pub fn refresh_organization(&mut self) {
        if !matches!(
            self.active_page,
            NavPage::Organization
                | NavPage::Project
                | NavPage::NewProject
                | NavPage::Discover
        ) {
            return;
        }
        self.organization.error = self
            .load_organization()
            .err()
            .map(|error| error.user_message().to_owned());
    }

    fn load_organization(&mut self) -> Result<(), CoreError> {
        if self.active_page == NavPage::Discover {
            let search = Some(self.organization.catalog_search.clone());
            self.organization.catalog =
                snapshot!(self, SnapshotQuery::CrewCatalog { search }, CrewCatalog)?.entries;
        }
        let organizations =
            snapshot!(self, SnapshotQuery::OrganizationList, OrganizationList)?.organizations;
        let known = |id: &String| organizations.iter().any(|o| &o.id == id);
        if !self.organization.selected_id.as_ref().is_some_and(known) {
            self.organization.selected_id = organizations.first().map(|o| o.id.clone());
            self.close_organization_details();
            self.organization.project_id = None;
        }
        self.organization.organizations = organizations;
        let Some(organization_id) = self.organization.selected_id.clone() else {
            self.organization.overview = None;
            return Ok(());
        };
        let overview = snapshot!(
            self,
            SnapshotQuery::OrganizationOverview { organization_id },
            OrganizationOverview
        )?;
        let known = |id: &String| overview.projects.iter().any(|p| &p.project.id == id);
        if !self.organization.project_id.as_ref().is_some_and(known) {
            self.organization.project_id = overview.projects.first().map(|p| p.project.id.clone());
        }
        self.organization.overview = Some(overview);

        if let Some(plan) = &self.organization.plan {
            let task_id = plan.plan.id.clone();
            self.organization.plan =
                snapshot!(self, SnapshotQuery::PlanDetail { task_id }, PlanDetail).ok();
        }
        match self.organization.tab {
            OrganizationTab::Studio => {
                self.organization.studio =
                    Some(snapshot!(self, SnapshotQuery::StudioStatus, StudioStatus)?);
                self.organization.has_studio_crew = match &self.organization.project_id {
                    Some(id) => self
                        .engine
                        .storage
                        .list_project_participants(id)?
                        .iter()
                        .any(|p| p.role == "creative-director"),
                    None => false,
                };
            }
            OrganizationTab::Automations => {
                self.organization.automations = match self.organization.project_id.clone() {
                    Some(project_id) => Some(snapshot!(
                        self,
                        SnapshotQuery::ProjectAutomations { project_id },
                        ProjectAutomations
                    )?),
                    None => None,
                };
            }
            _ => {}
        }
        if self.active_page == NavPage::Project {
            self.load_workspace()?;
        }
        Ok(())
    }

    pub fn close_organization_details(&mut self) {
        self.organization.plan = None;
        self.organization.artifact = None;
        self.organization.crew_preview = None;
    }

    /// Runs a command and returns the id it created, or an empty id when it creates nothing.
    fn organization_command(&mut self, command: Command, done: &str) -> Option<String> {
        let outcome = self.dispatch(command).ok()?;
        self.toast_message = Some(done.to_owned());
        Some(match outcome.result {
            CommandResult::Created { id } => id,
            _ => String::new(),
        })
    }

    fn refuse(&mut self, reason: &str) -> bool {
        self.status_banner = Some(reason.to_owned());
        false
    }

    pub fn selected_organization(&self) -> Option<&Organization> {
        let id = self.organization.selected_id.as_ref()?;
        self.organization.organizations.iter().find(|o| &o.id == id)
    }

    pub fn selected_project(&self) -> Option<&ProjectProgress> {
        let id = self.organization.project_id.as_ref()?;
        self.organization
            .overview
            .as_ref()?
            .projects
            .iter()
            .find(|p| &p.project.id == id)
    }

    pub fn project_name(&self, project_id: &str) -> String {
        self.organization
            .overview
            .iter()
            .flat_map(|o| &o.projects)
            .find(|p| p.project.id == project_id)
            .map(|p| p.project.name.clone())
            .unwrap_or_default()
    }

    pub fn select_organization(&mut self, id: &str) {
        self.organization.selected_id = Some(id.to_owned());
        self.organization.project_id = None;
        self.close_organization_details();
        self.refresh_organization();
    }

    pub fn select_project(&mut self, id: &str) {
        self.organization.project_id = Some(id.to_owned());
        self.close_organization_details();
        self.refresh_organization();
    }

    fn need_project(&mut self) -> Option<String> {
        let id = self.organization.project_id.clone();
        if id.is_none() {
            self.refuse("Create a project first.");
        }
        id
    }

    pub fn create_organization(&mut self, name: &str) -> bool {
        let command = Command::CreateOrganization {
            name: name.trim().into(),
        };
        let Some(id) = self.organization_command(command, "Organization created") else {
            return false;
        };
        self.select_organization(&id);
        true
    }

    pub fn add_example_organization(&mut self) -> bool {
        let command = Command::InstallReferenceOrganization {
            name: "Example company".into(),
        };
        let Some(id) =
            self.organization_command(command, "Example added. Nothing runs until you start it.")
        else {
            return false;
        };
        self.select_organization(&id);
        true
    }

    fn remove_organization(&mut self) -> bool {
        let Some(organization_id) = self.organization.selected_id.clone() else {
            return false;
        };
        let command = Command::DeleteOrganization {
            organization_id,
            remove_unused_crew: true,
        };
        self.organization_command(command, "Organization removed")
            .is_some()
    }

    /// Finishes the open dialog. It stays open, with the reason shown, when something is wrong.
    pub fn submit_organization_dialog(&mut self, text: &str) -> bool {
        let Some(dialog) = self.organization.dialog.clone() else {
            return false;
        };
        let done = match dialog {
            OrganizationDialog::NewOrganization => self.create_organization(text),
            OrganizationDialog::RemoveOrganization => self.remove_organization(),
            OrganizationDialog::RequestChanges { artifact_id } => {
                self.request_changes(&artifact_id, text)
            }
            // Sharing also needs a place to save the file, so the window handles it.
            OrganizationDialog::ShareCrew => false,
        };
        if done {
            self.organization.dialog = None;
        }
        done
    }

    fn show_new_plan(&mut self, plan_id: &str) {
        self.organization.artifact = None;
        self.organization.tab = OrganizationTab::Work;
        self.open_plan(plan_id);
    }

    pub fn assign_work(&mut self, instruction: &str) -> bool {
        let Some(project_id) = self.need_project() else {
            return false;
        };
        let command = Command::AssignWork {
            project_id,
            instruction: instruction.trim().into(),
        };
        let Some(id) = self.organization_command(command, "Work assigned") else {
            return false;
        };
        self.show_new_plan(&id);
        true
    }

    pub fn open_plan(&mut self, task_id: &str) {
        let query = SnapshotQuery::PlanDetail {
            task_id: task_id.into(),
        };
        match snapshot!(self, query, PlanDetail) {
            Ok(plan) => self.organization.plan = Some(plan),
            Err(error) => {
                self.refuse(error.user_message());
            }
        }
    }

    pub fn start_open_plan(&mut self) -> bool {
        let Some(task_id) = self.organization.plan.as_ref().map(|p| p.plan.id.clone()) else {
            return false;
        };
        self.organization_command(Command::StartTaskPlan { task_id }, "Plan started")
            .is_some()
    }

    pub fn repeat_open_plan(&mut self, every: RepeatEvery) -> bool {
        let Some(plan) = &self.organization.plan else {
            return false;
        };
        let automation = AutomationDraft {
            id: None,
            project_id: plan.plan.project_id.clone(),
            name: plan.plan.title.chars().take(120).collect(),
            enabled: true,
            trigger: AutomationTrigger::Interval {
                every_minutes: match every {
                    RepeatEvery::Day => 24 * 60,
                    RepeatEvery::Week => 7 * 24 * 60,
                },
            },
            plan: plan.repeat_draft(),
            require_approval: true,
            max_active_runs: 1,
            max_runs_per_day: 3,
        };
        let command = Command::SaveAutomation { automation };
        if self
            .organization_command(command, "Repeats on schedule, after you approve each run")
            .is_none()
        {
            return false;
        }
        self.open_organization(OrganizationTab::Automations);
        true
    }

    pub fn set_automation_enabled(&mut self, automation: &Automation, enabled: bool) -> bool {
        let automation = automation.clone();
        let draft = AutomationDraft {
            id: Some(automation.id),
            project_id: automation.project_id,
            name: automation.name,
            enabled,
            trigger: automation.trigger,
            plan: automation.plan,
            require_approval: automation.require_approval,
            max_active_runs: automation.max_active_runs,
            max_runs_per_day: automation.max_runs_per_day,
        };
        let done = if enabled {
            "Automation on"
        } else {
            "Automation paused"
        };
        self.organization_command(Command::SaveAutomation { automation: draft }, done)
            .is_some()
    }

    pub fn run_automation(&mut self, automation_id: &str) -> bool {
        let command = Command::RunAutomationNow {
            automation_id: automation_id.into(),
        };
        self.organization_command(command, "Run requested")
            .is_some()
    }

    pub fn delete_automation(&mut self, automation_id: &str) -> bool {
        let command = Command::DeleteAutomation {
            automation_id: automation_id.into(),
        };
        self.organization_command(command, "Automation deleted")
            .is_some()
    }

    /// What to tell a person about an automation run, when it needs them.
    pub fn automation_notice(
        &self,
        automation_id: &str,
        status: AutomationRunStatus,
    ) -> Option<String> {
        let what = match status {
            AutomationRunStatus::AwaitingApproval => "is waiting for your approval.",
            AutomationRunStatus::Failed => "could not finish.",
            _ => return None,
        };
        let automation = self.engine.storage.get_automation(automation_id).ok()?;
        Some(format!("{} {what}", automation.name))
    }

    pub(crate) fn owner_id(&self) -> String {
        self.engine
            .storage
            .local_actor_id()
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    pub fn decide(&mut self, decision: &PendingDecision, approve: bool) -> bool {
        let command = match &decision.kind {
            DecisionKind::Artifact { approval_id, .. } => Command::ResolveArtifactApproval {
                approval_id: approval_id.clone(),
                reviewer_id: self.owner_id(),
                reviewer_kind: ParticipantKind::OrganizationMember,
                decision: if approve {
                    ArtifactApprovalDecision::Approve
                } else {
                    ArtifactApprovalDecision::Reject
                },
                note: None,
            },
            DecisionKind::AutomationRun { run_id } => Command::ResolveAutomationRun {
                run_id: run_id.clone(),
                approve,
            },
            DecisionKind::Tool { request_id, .. } => Command::ResolveApproval {
                request_id: request_id.clone(),
                decision: if approve {
                    ApprovalDecision::Accept
                } else {
                    ApprovalDecision::Decline
                },
            },
        };
        let done = if approve { "Approved" } else { "Declined" };
        self.organization_command(command, done).is_some()
    }

    pub fn install_studio_crew(&mut self) -> bool {
        let Some(project_id) = self.need_project() else {
            return false;
        };
        self.organization_command(
            Command::InstallStudioCrew { project_id },
            "The creative crew joined the project",
        )
        .is_some()
    }

    pub fn start_production(&mut self, kind: ArtifactKind, brief: &str) -> bool {
        let Some(project_id) = self.need_project() else {
            return false;
        };
        let brief = brief.trim();
        if brief.is_empty() {
            return self.refuse("Describe what you want made.");
        }
        let command = Command::StartStudioProduction {
            project_id,
            kind,
            title: brief
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(80)
                .collect(),
            brief: brief.into(),
        };
        let Some(id) = self.organization_command(command, "Production started") else {
            return false;
        };
        self.show_new_plan(&id);
        true
    }

    pub fn open_artifact(&mut self, artifact_id: &str) {
        match self.load_artifact(artifact_id) {
            Ok(open) => self.organization.artifact = Some(open),
            Err(error) => {
                self.refuse(error.user_message());
            }
        }
    }

    fn load_artifact(&self, artifact_id: &str) -> Result<OpenArtifact, CoreError> {
        let participant_id = self.owner_id();
        let participant_kind = ParticipantKind::OrganizationMember;
        let artifact = snapshot!(
            self,
            SnapshotQuery::ArtifactDetail {
                artifact_id: artifact_id.into(),
                participant_id: participant_id.clone(),
                participant_kind,
            },
            ArtifactDetail
        )?
        .artifact;
        let preview = snapshot!(
            self,
            SnapshotQuery::ArtifactPreview {
                artifact_id: artifact_id.into(),
                version: artifact.current_version,
                participant_id: participant_id.clone(),
                participant_kind,
            },
            ArtifactPreview
        )?;
        let format = image_format(&preview.media_type);
        let is_deck = artifact.kind == ArtifactKind::Presentation;
        let content = if format.is_some() || is_deck {
            self.artifact_content(artifact_id, artifact.current_version)
        } else {
            None
        };
        let slides = content
            .as_deref()
            .filter(|_| is_deck)
            .and_then(|content| slides_from_html(&String::from_utf8_lossy(content)))
            .unwrap_or_default();
        // The same file opened again after news stays on its slide.
        let slide = self
            .organization
            .artifact
            .as_ref()
            .filter(|open| {
                open.artifact.id == artifact.id
                    && open.artifact.current_version == artifact.current_version
            })
            .map_or(0, |open| open.slide);
        let image = format
            .zip(content)
            .map(|(format, content)| Arc::new(Image::from_bytes(format, content)));
        Ok(OpenArtifact {
            artifact,
            preview,
            image,
            slide: slide.min(slides.len().saturating_sub(1)),
            slides,
        })
    }

    /// The open file's name and content, for saving a copy.
    /// What a person may read, also while it waits for their review.
    fn artifact_content(&self, artifact_id: &str, version: u64) -> Option<Vec<u8>> {
        self.engine
            .storage
            .read_artifact_version_content(
                artifact_id,
                version,
                &self.owner_id(),
                ParticipantKind::OrganizationMember,
            )
            .ok()
    }

    pub fn turn_slide(&mut self, by: isize) {
        if let Some(open) = &mut self.organization.artifact {
            let last = open.slides.len().saturating_sub(1);
            open.slide = open.slide.saturating_add_signed(by).min(last);
        }
    }

    /// Puts the open video or sound where the person's own player can read it. The copy is
    /// inside Nomi's data and replaces the one before. Nothing that could run is copied.
    pub fn playable_file(&mut self) -> Option<std::path::PathBuf> {
        let open = self.organization.artifact.as_ref()?;
        if !open.is_playable() {
            return None;
        }
        let name = export_file_name(&open.artifact.title, &open.preview.media_type);
        let content = self.artifact_content(&open.artifact.id, open.artifact.current_version);
        let folder = self.engine.storage.data_dir().join("playing");
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join(name);
        let written = content.is_some_and(|content| {
            std::fs::create_dir_all(&folder).is_ok() && std::fs::write(&path, content).is_ok()
        });
        if !written {
            self.status_banner = Some("This file could not be opened.".into());
            return None;
        }
        Some(path)
    }

    pub fn export_open_artifact(&mut self) -> Option<(String, Vec<u8>)> {
        let artifact = &self.organization.artifact.as_ref()?.artifact;
        let command = Command::ExportArtifact {
            artifact_id: artifact.id.clone(),
            version: artifact.current_version,
            participant_id: self.owner_id(),
            participant_kind: ParticipantKind::OrganizationMember,
            format: ArtifactExportFormat::Original,
        };
        match self.dispatch(command).ok()?.result {
            CommandResult::ArtifactExported { export, content } => {
                Some((export.file_name, content))
            }
            _ => None,
        }
    }

    pub(crate) fn request_changes(&mut self, artifact_id: &str, feedback: &str) -> bool {
        let command = Command::RequestArtifactRevision {
            artifact_id: artifact_id.into(),
            participant_id: self.owner_id(),
            participant_kind: ParticipantKind::OrganizationMember,
            feedback: feedback.trim().into(),
        };
        let Some(id) = self.organization_command(command, "Changes requested") else {
            return false;
        };
        self.show_new_plan(&id);
        true
    }

    /// Signs the project's crew. Returns the file name and content to save. Plans stay private.
    pub fn share_crew(&mut self, name: &str) -> Option<(String, String)> {
        let project_id = self.need_project()?;
        let slug = slug(name);
        let query = SnapshotQuery::CrewCatalog { search: None };
        let version = snapshot!(self, query, CrewCatalog)
            .ok()?
            .entries
            .iter()
            .filter(|entry| entry.is_mine && entry.slug == slug)
            .filter_map(|entry| parse_version(&entry.version))
            .max()
            .map_or("1.0.0".to_owned(), |(major, minor, patch)| {
                format!("{major}.{minor}.{}", patch + 1)
            });
        let command = Command::PublishCrew {
            project_id,
            slug: slug.clone(),
            name: name.trim().into(),
            version: version.clone(),
            description: String::new(),
            plan_task_ids: vec![],
            based_on: None,
        };
        match self.dispatch(command).ok()?.result {
            CommandResult::ExportedJson { payload } => {
                Some((format!("{slug}-{version}.json"), payload.to_string()))
            }
            _ => None,
        }
    }

    /// Checks a crew file and shows what is in it. Nothing is saved.
    pub fn preview_crew_file(&mut self, file: &str) -> bool {
        let query = SnapshotQuery::CrewPackageFile {
            package: file.into(),
        };
        self.show_crew(query, Some(file.into()))
    }

    pub fn preview_catalog_crew(&mut self, digest: &str) -> bool {
        let query = SnapshotQuery::CrewPackageDetail {
            digest: digest.into(),
        };
        self.show_crew(query, None)
    }

    fn show_crew(&mut self, query: SnapshotQuery, file: Option<String>) -> bool {
        match snapshot!(self, query, CrewPackagePreview) {
            Ok(preview) => {
                self.organization.crew_preview = Some(CrewFilePreview { preview, file });
                true
            }
            Err(error) => self.refuse(error.user_message()),
        }
    }

    /// Installs exactly the crew on screen into the selected project.
    pub fn install_previewed_crew(&mut self) -> bool {
        let Some(project_id) = self.need_project() else {
            return false;
        };
        let Some(shown) = &self.organization.crew_preview else {
            return false;
        };
        let digest = shown.preview.digest.clone();
        if let Some(package) = shown.file.clone() {
            if self
                .dispatch(Command::ImportCrewPackage { package })
                .is_err()
            {
                return false;
            }
        }
        let command = Command::InstallCrewPackage { digest, project_id };
        if self
            .organization_command(command, "Crew joined the project")
            .is_none()
        {
            return false;
        }
        self.organization.crew_preview = None;
        true
    }
}

pub fn read_crew_file(path: &Path) -> Result<String, &'static str> {
    let file = std::fs::File::open(path).map_err(|_| "Could not open that file.")?;
    let mut text = String::new();
    file.take(MAX_CREW_FILE_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|_| "That file is not a crew file.")?;
    if text.len() as u64 > MAX_CREW_FILE_BYTES {
        return Err("That file is too large to be a crew file.");
    }
    Ok(text)
}

fn image_format(media_type: &str) -> Option<ImageFormat> {
    match media_type {
        "image/png" => Some(ImageFormat::Png),
        "image/jpeg" => Some(ImageFormat::Jpeg),
        "image/webp" => Some(ImageFormat::Webp),
        _ => None,
    }
}

fn slug(name: &str) -> String {
    let words: Vec<String> = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let slug = words.join("-");
    // Package names start with a letter.
    if slug.starts_with(|c: char| c.is_ascii_lowercase()) {
        slug
    } else {
        format!("crew-{slug}").trim_end_matches('-').to_owned()
    }
}

pub fn task_status_label(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Pending => "Waiting",
        TaskStatus::InProgress => "Working",
        TaskStatus::Succeeded => "Done",
        TaskStatus::Failed => "Needs attention",
        TaskStatus::Cancelled => "Cancelled",
    }
}

pub fn run_status_label(status: AutomationRunStatus) -> &'static str {
    match status {
        AutomationRunStatus::AwaitingApproval => "Needs approval",
        AutomationRunStatus::Running => "Working",
        AutomationRunStatus::Succeeded => "Done",
        AutomationRunStatus::Failed => "Needs attention",
        AutomationRunStatus::Cancelled => "Cancelled",
        AutomationRunStatus::Skipped => "Skipped",
    }
}

pub fn artifact_kind_label(kind: ArtifactKind) -> &'static str {
    match kind {
        ArtifactKind::Code => "Code",
        ArtifactKind::Document => "Document",
        ArtifactKind::Presentation => "Presentation",
        ArtifactKind::Image => "Image",
        ArtifactKind::Video => "Video",
        ArtifactKind::Audio => "Audio",
        ArtifactKind::SocialContent => "Social posts",
        ArtifactKind::Campaign => "Campaign",
        ArtifactKind::Other => "File",
    }
}

pub fn capability_label(capability: CapabilityId) -> &'static str {
    match capability {
        CapabilityId::CodeExecute => "Run code",
        CapabilityId::CodeRepository => "Code repositories",
        CapabilityId::ResearchWeb => "Web research",
        CapabilityId::DocumentCreate => "Documents",
        CapabilityId::PresentationCreate => "Presentations",
        CapabilityId::ImageGenerate => "Images",
        CapabilityId::VideoGenerate => "Generated video",
        CapabilityId::AudioGenerate => "Narration",
        CapabilityId::MediaEdit => "Video editing",
        CapabilityId::BrowserAutomate => "Browser",
    }
}

pub fn trigger_label(trigger: AutomationTrigger) -> String {
    match trigger {
        AutomationTrigger::Manual => "When you run it".into(),
        AutomationTrigger::Interval { every_minutes } => match every_minutes {
            1440 => "Every day".into(),
            10080 => "Every week".into(),
            60 => "Every hour".into(),
            m if m % 1440 == 0 => format!("Every {} days", m / 1440),
            m if m % 60 == 0 => format!("Every {} hours", m / 60),
            m => format!("Every {m} minutes"),
        },
        AutomationTrigger::Daily { utc_minute } => format!(
            "Every day at {:02}:{:02} UTC",
            utc_minute / 60,
            utc_minute % 60
        ),
        AutomationTrigger::Event { event } => match event {
            AutomationEvent::PlanSucceeded => "When a plan finishes",
            AutomationEvent::PlanFailed => "When a plan needs attention",
            AutomationEvent::ArtifactApproved => "When a file is approved",
        }
        .into(),
    }
}

pub fn age_label(at_ms: u64, now_ms: u64) -> String {
    let minutes = now_ms.saturating_sub(at_ms) / 60_000;
    match minutes {
        0 => "Just now".into(),
        1..=59 => format!("{minutes}m ago"),
        60..=1439 => format!("{}h ago", minutes / 60),
        _ => format!("{}d ago", minutes / 1440),
    }
}

pub fn ago(at_ms: u64) -> String {
    age_label(at_ms, current_time_ms())
}

#[cfg(test)]
#[path = "organization_tests.rs"]
mod tests;
