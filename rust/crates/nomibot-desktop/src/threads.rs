//! Every conversation in one list: chats with the crew, crew rooms, and projects.

use crate::organization::snapshot;
use crate::projects::{describe, last_change, questions};
use crate::state::{DesktopAppState, NavPage};
use nomibot_core::*;

/// Older chats stay with their crew member, on the Crew page.
const MOST_CHATS: u32 = 100;
/// Every crew starts with this member, who answers when nobody else was chosen.
const LEAD: &str = "atlas";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreadPlace {
    Chat { agent_id: String, thread_id: String },
    Room { id: String },
    Project { organization_id: String, id: String },
}

#[derive(Debug, Clone)]
pub struct ThreadRow {
    pub place: ThreadPlace,
    pub title: String,
    pub last: String,
    pub updated_at_ms: u64,
    pub waiting: bool,
}

#[derive(Default)]
pub struct ThreadsState {
    pub rows: Vec<ThreadRow>,
    pub search: String,
    pub waiting_only: bool,
    /// Whether the open conversation is a room rather than a chat.
    pub in_room: bool,
    /// Why the list could not load.
    pub error: Option<String>,
}

/// The first line, short enough for a list.
fn one_line(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    line.chars().take(120).collect()
}

impl DesktopAppState {
    /// Reloads the list. Does nothing while another page is open.
    pub fn refresh_threads(&mut self) {
        if self.active_page != NavPage::Threads {
            return;
        }
        match self.load_threads() {
            Ok(rows) => {
                self.threads.rows = rows;
                self.threads.error = None;
            }
            Err(error) => self.threads.error = Some(error.user_message().to_owned()),
        }
    }

    fn load_threads(&self) -> Result<Vec<ThreadRow>, CoreError> {
        let mut rows = Vec::new();
        for thread in self.engine.storage.recent_threads(MOST_CHATS)? {
            let last = match thread.last {
                _ if thread.waiting => "Waiting for you".into(),
                text if thread.from_person => format!("You: {}", one_line(&text)),
                text => one_line(&text),
            };
            rows.push(ThreadRow {
                place: if thread.is_room {
                    ThreadPlace::Room {
                        id: thread.conversation_id,
                    }
                } else {
                    ThreadPlace::Chat {
                        agent_id: thread.conversation_id,
                        thread_id: thread.thread_id,
                    }
                },
                title: thread.title,
                last,
                updated_at_ms: thread.updated_at_ms,
                waiting: thread.waiting,
            });
        }
        for organization in self.engine.storage.list_organizations()? {
            let organization_id = organization.id;
            let query = SnapshotQuery::OrganizationOverview {
                organization_id: organization_id.clone(),
            };
            let overview = snapshot!(self, query, OrganizationOverview)?;
            for progress in &overview.projects {
                let waiting = questions(&overview).any(|q| q.project_id == progress.project.id);
                let project = describe(progress, waiting);
                rows.push(ThreadRow {
                    place: ThreadPlace::Project {
                        organization_id: organization_id.clone(),
                        id: project.id,
                    },
                    title: project.name,
                    last: if waiting {
                        "Waiting for you".into()
                    } else {
                        project.about
                    },
                    updated_at_ms: last_change(progress),
                    waiting,
                });
            }
        }
        rows.sort_by_key(|row| std::cmp::Reverse(row.updated_at_ms));
        Ok(rows)
    }

    pub fn shown_threads(&self) -> Vec<ThreadRow> {
        let search = self.threads.search.trim().to_lowercase();
        let rows = self.new_thread_row().into_iter().chain(self.threads.rows.iter().cloned());
        rows.filter(|row| row.waiting || !self.threads.waiting_only)
            .filter(|row| row.title.to_lowercase().contains(&search))
            .collect()
    }

    /// The open thread, while nothing has been said in it.
    fn new_thread_row(&self) -> Option<ThreadRow> {
        let open = self.conversation.as_ref()?;
        if self.in_room() || !open.messages.is_empty() {
            return None;
        }
        let thread = open.threads.iter().find(|t| t.id == open.thread_id && !t.is_main)?;
        Some(ThreadRow {
            place: ThreadPlace::Chat {
                agent_id: thread.agent_id.clone(),
                thread_id: thread.id.clone(),
            },
            title: thread.title.clone(),
            last: "No messages yet".into(),
            updated_at_ms: thread.updated_at_ms,
            waiting: false,
        })
    }

    /// Whether messages go to a crew room rather than to one crew member.
    pub fn in_room(&self) -> bool {
        match self.active_page {
            NavPage::Channels => true,
            NavPage::Threads => self.threads.in_room,
            _ => false,
        }
    }

    pub fn is_open_thread(&self, place: &ThreadPlace) -> bool {
        match place {
            ThreadPlace::Room { id } => {
                self.in_room() && self.selected_channel_id.as_ref() == Some(id)
            }
            ThreadPlace::Chat {
                agent_id,
                thread_id,
            } => !self.in_room() && self.is_on_screen(agent_id, thread_id),
            ThreadPlace::Project { .. } => false,
        }
    }

    pub fn is_on_screen(&self, conversation_id: &str, thread_id: &str) -> bool {
        let open = self.conversation.as_ref();
        self.active_conversation_id() == conversation_id
            && open.is_none_or(|open| open.thread_id == thread_id)
    }

    /// Shows a conversation when Threads opens: the one that was open, or the latest.
    pub(crate) fn choose_thread(&mut self) {
        let rows = &self.threads.rows;
        if self.new_thread_row().is_some() || rows.iter().any(|r| self.is_open_thread(&r.place)) {
            return;
        }
        let talk = |row: &&ThreadRow| !matches!(row.place, ThreadPlace::Project { .. });
        if let Some(place) = rows.iter().find(talk).map(|row| row.place.clone()) {
            self.open_thread(&place);
        }
    }

    pub fn open_thread(&mut self, place: &ThreadPlace) {
        // Words still being written belong to the conversation that was open.
        self.streaming_draft.clear();
        self.streaming_thinking.clear();
        match place {
            ThreadPlace::Project {
                organization_id,
                id,
            } => {
                self.show_organization(organization_id);
                self.open_project(id);
                return;
            }
            ThreadPlace::Room { id } => {
                self.selected_channel_id = Some(id.clone());
                self.threads.in_room = true;
            }
            ThreadPlace::Chat {
                agent_id,
                thread_id,
            } => {
                self.selected_agent_id = agent_id.clone();
                self.selected_thread_id = Some(thread_id.clone());
                self.threads.in_room = false;
            }
        }
        self.active_page = NavPage::Threads;
        self.reset_chat_pagination();
        self.refresh_all();
        self.refresh_threads();
    }

    /// Who does something when nobody else was chosen.
    pub fn lead_id(&self) -> String {
        let mut crew = self.overview.iter().flat_map(|o| &o.agents);
        match crew.find(|a| a.agent.id == LEAD) {
            Some(lead) => lead.agent.id.clone(),
            None => self.selected_agent_id.clone(),
        }
    }

    /// Opens an empty thread with the lead of the crew.
    pub fn start_thread(&mut self) {
        self.start_thread_with(&self.lead_id());
    }

    /// Opens an empty thread with one crew member. One that is still empty is used again.
    pub fn start_thread_with(&mut self, agent_id: &str) {
        let agent_id = agent_id.to_owned();
        let threads = self.engine.storage.list_threads(&agent_id).unwrap_or_default();
        let empty = |t: &ThreadSummary| t.message_count == 0 && t.title == NEW_THREAD_TITLE;
        let thread_id = match threads.into_iter().find(empty) {
            Some(thread) => thread.id,
            None => {
                let command = Command::CreateThread {
                    agent_id: agent_id.clone(),
                    title: NEW_THREAD_TITLE.into(),
                };
                match self.dispatch(command).map(|outcome| outcome.result) {
                    Ok(CommandResult::Created { id }) => id,
                    _ => return,
                }
            }
        };
        self.threads.waiting_only = false;
        self.threads.search.clear();
        self.open_thread(&ThreadPlace::Chat {
            agent_id,
            thread_id,
        });
    }
}

#[cfg(test)]
#[path = "threads_tests.rs"]
mod tests;
