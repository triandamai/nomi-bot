//! Making a crew member: a look, a name, and what they should help with. The engine picks the
//! specialist to build on.

use crate::ds::shapes::{AgentShapeName, AgentTone};
use crate::state::{provider_preset_defaults, DesktopAppState, ModelPickerProvider, NavPage};
use nomibot_core::*;
use nomibot_engine::base_name;
use tokio::task::JoinHandle;

pub struct Suggestion {
    pub name: &'static str,
    pub summary: &'static str,
    pub purpose: &'static str,
    pub shape: AgentShapeName,
    pub tone: AgentTone,
}

pub const SUGGESTIONS: [Suggestion; 4] = [
    Suggestion {
        name: "Inbox Helper",
        summary: "Drafts replies and keeps follow-ups from slipping.",
        purpose:
            "Draft replies to messages I paste in, and list the follow-ups I still owe people.",
        shape: AgentShapeName::SoftSquare,
        tone: AgentTone::Bloom,
    },
    Suggestion {
        name: "Slide Maker",
        summary: "Turns rough notes into a clear presentation.",
        purpose: "Turn my rough notes into a clear slide deck with one idea on each slide.",
        shape: AgentShapeName::SoftTriangle,
        tone: AgentTone::Sky,
    },
    Suggestion {
        name: "Bug Fixer",
        summary: "Finds what is broken and suggests a small fix.",
        purpose: "Find bugs in my code, explain the cause, and suggest the smallest fix.",
        shape: AgentShapeName::Cookie6,
        tone: AgentTone::Citrus,
    },
    Suggestion {
        name: "Shopping Scout",
        summary: "Compares products, prices, and reviews before you buy.",
        purpose: "Research and compare products, prices, and reviews before I buy something.",
        shape: AgentShapeName::Pentagon,
        tone: AgentTone::Tide,
    },
];

pub struct NewCrewState {
    pub shape: AgentShapeName,
    pub tone: AgentTone,
    pub base: CrewBase,
    /// The main crew member's model when nothing is chosen.
    pub model: Option<(ModelPickerProvider, String)>,
    pub creating: bool,
}

impl Default for NewCrewState {
    fn default() -> Self {
        Self {
            shape: AgentShapeName::Circle,
            tone: AgentTone::Dusk,
            base: CrewBase::Scout,
            model: None,
            creating: false,
        }
    }
}

pub type Creation = JoinHandle<Result<CommandOutcome, CoreError>>;

impl DesktopAppState {
    /// Opens the page with a fresh form, unless someone is still being created.
    pub fn open_new_crew(&mut self) {
        if !self.new_crew.creating {
            self.new_crew = NewCrewState::default();
        }
        self.go_to(NavPage::NewCrew);
    }

    /// The provider and model a new crew member will use.
    pub fn new_crew_model(&self) -> (ModelPickerProvider, String) {
        self.new_crew.model.clone().unwrap_or_else(|| {
            let agents = || self.overview.iter().flat_map(|o| &o.agents);
            let main = agents()
                .find(|a| a.agent.pinned)
                .or_else(|| agents().next());
            (
                self.model_provider_of(main),
                main.map(|a| a.agent.model_id.clone()).unwrap_or_default(),
            )
        })
    }

    /// Starts creating in the background, because Scout may need a while to choose.
    pub fn start_new_crew(&mut self, name: &str, purpose: &str) -> Option<Creation> {
        if self.new_crew.creating {
            return None;
        }
        if name.trim().is_empty() {
            self.status_banner = Some("Give your crew member a name.".into());
            return None;
        }
        let form = &self.new_crew;
        let model = form.model.clone().map(|(provider, model_id)| {
            let (runtime_kind, acp_flavor, provider_id) = match provider {
                ModelPickerProvider::Cli(flavor) => (AgentRuntimeKind::AcpCli, Some(flavor), None),
                ModelPickerProvider::Api(kind) => (
                    AgentRuntimeKind::Native,
                    None,
                    Some(provider_preset_defaults(kind).id.to_owned()),
                ),
            };
            AgentModel {
                runtime_kind,
                acp_flavor,
                provider_id,
                model_id,
            }
        });
        let command = Command::CreateCrewMember {
            draft: CrewMemberDraft {
                name: name.trim().into(),
                purpose: purpose.trim().into(),
                base: form.base,
                avatar_seed: format!("{}:{}", form.shape.slug(), form.tone.slug()),
                accent_color: form.tone.body_hex().into(),
                model,
            },
        };
        let envelope = self.envelope(command);
        let engine = self.engine.clone();
        self.new_crew.creating = true;
        self.status_banner = None;
        Some(
            self.runtime
                .spawn(async move { engine.dispatch_command(envelope).await }),
        )
    }

    /// Shows the result. Returns whether the crew member was created.
    pub fn finish_new_crew(&mut self, result: Result<CommandOutcome, CoreError>) -> bool {
        self.new_crew.creating = false;
        self.settle(&result);
        let Ok(CommandOutcome {
            result: CommandResult::Created { id },
            ..
        }) = result
        else {
            return false;
        };
        let agents = self.overview.iter().flat_map(|o| &o.agents);
        if let Some(agent) = agents.map(|a| &a.agent).find(|a| a.id == id) {
            let base = agent
                .base_soul_id
                .as_deref()
                .and_then(base_name)
                .unwrap_or("General helper");
            self.toast_message = Some(format!("{} joined your crew. Built on {base}.", agent.name));
        }
        // Someone who moved on to another page stays there.
        if self.active_page == NavPage::NewCrew {
            self.selected_agent_id = id;
            self.selected_thread_id = None;
            self.reset_chat_pagination();
            self.go_to(NavPage::Chats);
        }
        self.new_crew = NewCrewState::default();
        true
    }
}

#[cfg(test)]
#[path = "new_crew_tests.rs"]
mod tests;
