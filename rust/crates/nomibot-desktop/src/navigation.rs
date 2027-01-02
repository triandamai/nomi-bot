//! Moving around the app: pages, page search, closing what is on top, and notices.

use crate::state::{DesktopAppState, NavPage, WorkspaceHubTab};
use gpui_component::IconName;

pub const TOAST_MS: u64 = 4_000;
pub const WARNING_MS: u64 = 10_000;

/// The component demos are for people working on NomiBot itself.
pub const DEVELOPER_BUILD: bool = cfg!(debug_assertions);

/// The places in the side bar. Every page belongs to one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Home,
    Threads,
    Studio,
    Library,
    Workflows,
    Crew,
    Discover,
    Usage,
    Settings,
}

impl Place {
    pub const ALL: [Self; 9] = [
        Self::Home,
        Self::Threads,
        Self::Studio,
        Self::Library,
        Self::Workflows,
        Self::Crew,
        Self::Discover,
        Self::Usage,
        Self::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Threads => "Threads",
            Self::Studio => "Studio",
            Self::Library => "Library",
            Self::Workflows => "Workflows",
            Self::Crew => "Crew",
            Self::Discover => "Discover",
            Self::Usage => "Usage",
            Self::Settings => "Settings",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Home => IconName::LayoutDashboard,
            Self::Threads => IconName::Inbox,
            Self::Studio => IconName::Folder,
            Self::Library => IconName::BookOpen,
            Self::Workflows => IconName::GalleryVerticalEnd,
            Self::Crew => IconName::Bot,
            Self::Discover => IconName::Globe,
            Self::Usage => IconName::ChartPie,
            Self::Settings => IconName::Settings,
        }
    }
}

impl NavPage {
    pub fn place(self) -> Place {
        match self {
            Self::Home => Place::Home,
            Self::Threads => Place::Threads,
            Self::Organization | Self::NewProject | Self::Project => Place::Studio,
            Self::Chats | Self::Channels | Self::NewCrew => Place::Crew,
            Self::Discover => Place::Discover,
            Self::Library => Place::Library,
            Self::Usage => Place::Usage,
            Self::Workflows => Place::Workflows,
            Self::WorkspaceHub
            | Self::Scout
            | Self::Plugins
            | Self::Host
            | Self::ShowcaseSession
            | Self::DesignSystem => Place::Settings,
        }
    }
}

pub struct PageEntry {
    pub page: NavPage,
    pub icon: IconName,
    pub label: &'static str,
    pub hint: &'static str,
}

pub fn find_pages(query: &str, developer: bool) -> Vec<PageEntry> {
    let query = query.trim().to_lowercase();
    [
        (
            NavPage::Home,
            IconName::LayoutDashboard,
            "Home",
            "Start something new and see what needs you",
        ),
        (
            NavPage::Organization,
            IconName::Folder,
            "Studio",
            "Projects, and your organization's crew & automations",
        ),
        (
            NavPage::Threads,
            IconName::Inbox,
            "Threads",
            "Every conversation in one list",
        ),
        (
            NavPage::NewProject,
            IconName::Plus,
            "New Project",
            "Make a game, app, website, video, or slides",
        ),
        (
            NavPage::Chats,
            IconName::Bot,
            "Crew",
            "Talk with one crew member",
        ),
        (
            NavPage::Channels,
            IconName::Inbox,
            "Crew Rooms",
            "Shared rooms with several crew members",
        ),
        (
            NavPage::Discover,
            IconName::Globe,
            "Discover",
            "Crews to add or share",
        ),
        (
            NavPage::NewCrew,
            IconName::Plus,
            "New Crew Member",
            "Describe who you need",
        ),
        (
            NavPage::Scout,
            IconName::Bell,
            "Scout",
            "Follow-ups & quiet routines",
        ),
        (
            NavPage::Library,
            IconName::BookOpen,
            "Library",
            "Everyone in your crew, and what runs them",
        ),
        (
            NavPage::Workflows,
            IconName::GalleryVerticalEnd,
            "Workflows",
            "Steps your crew does again and again",
        ),
        (
            NavPage::Plugins,
            IconName::Settings2,
            "Plugins",
            "Tools, MCP, skills & memory",
        ),
        (
            NavPage::Host,
            IconName::SquareTerminal,
            "Remote Host",
            "Connect your phone",
        ),
        (
            NavPage::Usage,
            IconName::ChartPie,
            "Usage",
            "How much your crew worked",
        ),
        (
            NavPage::WorkspaceHub,
            IconName::Settings,
            "Settings",
            "Your name, permissions & setup",
        ),
        (
            NavPage::ShowcaseSession,
            IconName::Inbox,
            "All Components Session",
            "Developer demo",
        ),
        (
            NavPage::DesignSystem,
            IconName::Palette,
            "Design System",
            "Developer demo",
        ),
    ]
    .into_iter()
    .filter(|(page, ..)| {
        developer || !matches!(page, NavPage::ShowcaseSession | NavPage::DesignSystem)
    })
    .filter(|(_, _, label, hint)| {
        label.to_lowercase().contains(&query) || hint.to_lowercase().contains(&query)
    })
    .map(|(page, icon, label, hint)| PageEntry {
        page,
        icon,
        label,
        hint,
    })
    .collect()
}

/// The notice on screen and when it first appeared.
type Shown = Option<(String, u64)>;

#[derive(Default)]
pub struct NoticeTimes {
    toast: Shown,
    warning: Shown,
}

fn expire(notice: &mut Option<String>, shown: &mut Shown, lasts_ms: u64, now_ms: u64) -> bool {
    match (&*notice, &*shown) {
        (None, _) => *shown = None,
        (Some(text), Some((seen, since))) if text == seen => {
            if now_ms.saturating_sub(*since) >= lasts_ms {
                *notice = None;
                *shown = None;
                return true;
            }
        }
        (Some(text), _) => *shown = Some((text.clone(), now_ms)),
    }
    false
}

impl DesktopAppState {
    /// Removes notices that have been on screen long enough. Returns whether anything changed.
    pub fn clear_old_notices(&mut self, now_ms: u64) -> bool {
        let times = &mut self.notice_times;
        let toast = expire(&mut self.toast_message, &mut times.toast, TOAST_MS, now_ms);
        let warning = expire(
            &mut self.status_banner,
            &mut times.warning,
            WARNING_MS,
            now_ms,
        );
        toast || warning
    }

    pub fn go_to(&mut self, page: NavPage) {
        if page == NavPage::Threads && self.active_page != page {
            // Stays with the conversation that was just open.
            self.threads.in_room = self.active_page == NavPage::Channels;
        }
        self.active_page = page;
        self.command_palette_open = false;
        self.refresh_all();
        self.refresh_organization();
        self.refresh_home();
        self.refresh_threads();
        self.refresh_usage();
        if page == NavPage::Threads {
            self.choose_thread();
        }
    }

    pub fn open_place(&mut self, place: Place) {
        // Whatever was open inside a place closes, so its button always leads to its start.
        self.close_organization_details();
        self.close_workflow_draft();
        if place == Place::Settings {
            self.workspace_hub_tab = WorkspaceHubTab::Account;
        }
        self.go_to(match place {
            Place::Home => NavPage::Home,
            Place::Threads => NavPage::Threads,
            Place::Studio => NavPage::Organization,
            Place::Library => NavPage::Library,
            Place::Usage => NavPage::Usage,
            Place::Workflows => NavPage::Workflows,
            Place::Crew => NavPage::Chats,
            Place::Discover => NavPage::Discover,
            Place::Settings => NavPage::WorkspaceHub,
        });
    }

    pub fn settings_tab(&self) -> WorkspaceHubTab {
        match self.active_page {
            NavPage::Scout => WorkspaceHubTab::Scout,
            NavPage::Plugins => WorkspaceHubTab::Plugins,
            NavPage::Host => WorkspaceHubTab::Host,
            _ => self.workspace_hub_tab,
        }
    }

    pub fn crew_list_visible(&self) -> bool {
        self.rail_open && self.active_page.place() == Place::Crew
    }

    /// Opens a chat with one crew member: an earlier one, or their main chat.
    pub fn open_chat(&mut self, agent_id: &str, thread_id: Option<&str>) {
        self.selected_agent_id = agent_id.to_owned();
        self.selected_thread_id = thread_id.map(Into::into);
        self.reset_chat_pagination();
        self.go_to(NavPage::Chats);
    }

    /// Opens the first page listed in the search window.
    pub fn open_first_found_page(&mut self) -> bool {
        let Some(found) = find_pages(&self.command_query, DEVELOPER_BUILD)
            .into_iter()
            .next()
        else {
            return false;
        };
        self.go_to(found.page);
        true
    }

    /// Whether the main window is showing, rather than the welcome or a setup screen.
    pub fn is_set_up(&self) -> bool {
        self.profile.is_ready() && self.permissions.completed && self.agent_setup_completed
    }

    /// Closes whatever is on top. Returns whether there was anything to close.
    pub fn close_top_layer(&mut self) -> bool {
        if self.profile.legal_modal.take().is_some() {
            return true;
        }
        if self.profile.editing {
            self.profile.cancel_editing();
            return true;
        }
        for open in [&mut self.command_palette_open, &mut self.model_picker_open] {
            if std::mem::take(open) {
                return true;
            }
        }
        if self.organization.dialog.take().is_some()
            || std::mem::take(&mut self.console_open)
            || std::mem::take(&mut self.inspector_open)
        {
            return true;
        }
        match self.active_page {
            NavPage::Organization => {
                self.organization.artifact.take().is_some()
                    || self.organization.plan.take().is_some()
            }
            NavPage::Discover => self.organization.crew_preview.take().is_some(),
            NavPage::Workflows => {
                self.flows.choosing.take().is_some() || std::mem::take(&mut self.flows.removing)
            }
            NavPage::Home | NavPage::NewProject => self.new_project.open.take().is_some(),
            NavPage::Project => {
                std::mem::take(&mut self.workspace.choosing)
                    || self.workspace.changing.take().is_some()
                    || self.workspace.web.take().is_some()
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "navigation_tests.rs"]
mod tests;
