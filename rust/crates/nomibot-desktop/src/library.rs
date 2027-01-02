//! Everyone who can work for a person: who they are, what runs them, and a way to start talking.

use crate::state::DesktopAppState;
use crate::workspace::role_tag;

#[derive(Default)]
pub struct LibraryState {
    pub search: String,
    /// Who was chosen. The first one in the list is shown until then.
    pub selected: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: String,
    pub name: String,
    /// Empty when the name already says it.
    pub role: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberDetails {
    pub member: Member,
    /// What they were told about their work, as they read it.
    pub instructions: String,
    pub runs_on: String,
}

impl DesktopAppState {
    pub fn library_members(&self) -> Vec<Member> {
        let search = self.library.search.trim().to_lowercase();
        let mut crew: Vec<_> = self.overview.iter().flat_map(|o| &o.agents).collect();
        let lead = self.lead_id();
        crew.sort_by_key(|a| (a.agent.id != lead, a.agent.name.to_lowercase()));
        crew.into_iter().map(|a| Member {
            id: a.agent.id.clone(),
            name: a.agent.name.clone(),
            role: role_tag(&a.agent.name, &a.agent.title).unwrap_or_default(),
        })
        .filter(|m| {
            m.name.to_lowercase().contains(&search) || m.role.to_lowercase().contains(&search)
        })
        .collect()
    }

    /// The chosen member, or the first one listed when the search hides them.
    pub fn library_member(&self) -> Option<MemberDetails> {
        let mut members = self.library_members();
        let chosen = members.iter().position(|m| Some(&m.id) == self.library.selected.as_ref());
        if members.is_empty() {
            return None;
        }
        let member = members.swap_remove(chosen.unwrap_or(0));
        let mut crew = self.overview.iter().flat_map(|o| &o.agents);
        let status = crew.find(|a| a.agent.id == member.id)?;
        let provider = self.model_provider_of(Some(status)).label();
        let model = &status.agent.model_id;
        Some(MemberDetails {
            instructions: status.agent.system_soul.clone(),
            runs_on: if model.is_empty() {
                provider.to_owned()
            } else {
                format!("{provider} · {model}")
            },
            member,
        })
    }

    /// Makes the open member the one whose model is being chosen.
    pub fn choose_member_model(&mut self) -> bool {
        let Some(open) = self.library_member() else {
            return false;
        };
        if self.selected_agent_id != open.member.id {
            // The chat that was open belongs to someone else.
            self.selected_agent_id = open.member.id;
            self.selected_thread_id = None;
            self.reset_chat_pagination();
            self.refresh_all();
        }
        self.open_model_picker();
        true
    }

    pub fn start_member_thread(&mut self) {
        if let Some(open) = self.library_member() {
            self.start_thread_with(&open.member.id);
        }
    }
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;
