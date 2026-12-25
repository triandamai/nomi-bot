//! Keyboard shortcuts for the main window. They work wherever the focus is.

use crate::state::{NavPage, WorkspaceHubTab};
use crate::NomiBotApp;
use gpui::{actions, Action, AnyWindowHandle, App, Context, KeyBinding, WeakEntity, Window};

actions!(
    nomibot,
    [
        Search,
        OpenSettings,
        OpenHome,
        OpenChats,
        OpenRooms,
        OpenOrganization,
        CloseTopLayer
    ]
);

pub fn install(app: WeakEntity<NomiBotApp>, window: AnyWindowHandle, cx: &mut App) {
    // "secondary" is Command on a Mac and Control elsewhere.
    cx.bind_keys([
        KeyBinding::new("secondary-k", Search, None),
        KeyBinding::new("secondary-,", OpenSettings, None),
        KeyBinding::new("secondary-1", OpenHome, None),
        KeyBinding::new("secondary-2", OpenChats, None),
        KeyBinding::new("secondary-3", OpenRooms, None),
        KeyBinding::new("secondary-4", OpenOrganization, None),
        KeyBinding::new("escape", CloseTopLayer, None),
    ]);

    let on = Installer { app, window };
    on.action::<Search>(cx, |this, window, cx| {
        if this.state.is_set_up() {
            this.toggle_command_palette(window, cx);
        }
    });
    on.action::<OpenSettings>(cx, |this, _, _| {
        if this.state.is_set_up() {
            this.state.command_palette_open = false;
            this.state.open_workspace_hub(WorkspaceHubTab::Account);
        }
    });
    on.page::<OpenHome>(cx, NavPage::Home);
    on.page::<OpenChats>(cx, NavPage::Chats);
    on.page::<OpenRooms>(cx, NavPage::Channels);
    on.page::<OpenOrganization>(cx, NavPage::Organization);
    on.action::<CloseTopLayer>(cx, |this, _, _| {
        this.state.close_top_layer();
    });
}

struct Installer {
    app: WeakEntity<NomiBotApp>,
    window: AnyWindowHandle,
}

impl Installer {
    fn page<A: Action>(&self, cx: &mut App, page: NavPage) {
        self.action::<A>(cx, move |this, _, _| {
            if this.state.is_set_up() {
                this.state.go_to(page);
            }
        });
    }

    fn action<A: Action>(
        &self,
        cx: &mut App,
        run: impl Fn(&mut NomiBotApp, &mut Window, &mut Context<NomiBotApp>) + Copy + 'static,
    ) {
        let (app, window) = (self.app.clone(), self.window);
        cx.on_action::<A>(move |_, cx| {
            let app = app.clone();
            // The window is busy while it handles the key press.
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| {
                    let _ = app.update(cx, |this, cx| {
                        run(this, window, cx);
                        cx.notify();
                    });
                });
            });
        });
    }
}
