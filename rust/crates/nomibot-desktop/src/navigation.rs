//! Moving around the app: pages, page search, closing what is on top, and notices.

use crate::state::{DesktopAppState, NavPage};
use gpui_component::IconName;

pub const TOAST_MS: u64 = 4_000;
pub const WARNING_MS: u64 = 10_000;

/// The component demos are for people working on NomiBot itself.
pub const DEVELOPER_BUILD: bool = cfg!(debug_assertions);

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
            "Ask for something and see what needs you",
        ),
        (
            NavPage::Chats,
            IconName::Inbox,
            "Crew Chats",
            "Direct conversations",
        ),
        (
            NavPage::Channels,
            IconName::Globe,
            "Project Rooms",
            "Shared rooms with several crew members",
        ),
        (
            NavPage::Organization,
            IconName::Building2,
            "Organization",
            "Projects, plans, Studio & automations",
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
            NavPage::Workflows,
            IconName::GalleryVerticalEnd,
            "Workflows",
            "Repeatable steps",
        ),
        (
            NavPage::Plugins,
            IconName::Settings2,
            "Plugins Studio",
            "Tools, MCP, skills & memory",
        ),
        (
            NavPage::Host,
            IconName::SquareTerminal,
            "Remote Host",
            "Connect your phone",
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
        self.active_page = page;
        self.command_palette_open = false;
        self.refresh_all();
        self.refresh_organization();
        self.refresh_home();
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
        self.active_page == NavPage::Organization
            && (self.organization.artifact.take().is_some()
                || self.organization.crew_preview.take().is_some()
                || self.organization.plan.take().is_some())
    }
}

#[cfg(test)]
#[path = "navigation_tests.rs"]
mod tests;
