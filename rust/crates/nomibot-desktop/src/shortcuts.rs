//! Keyboard shortcuts for the main window. They work wherever the focus is.

use crate::navigation::Place;
use crate::NomiBotApp;
use gpui::{actions, Action, AnyWindowHandle, App, Context, KeyBinding, WeakEntity, Window};

actions!(
    nomibot,
    [
        Search,
        OpenSettings,
        OpenHome,
        OpenStudio,
        OpenThreads,
        OpenWorkflows,
        OpenLibrary,
        OpenUsage,
        OpenCrew,
        OpenDiscover,
        CloseTopLayer
    ]
);

pub fn install(app: WeakEntity<NomiBotApp>, window: AnyWindowHandle, cx: &mut App) {
    // "secondary" is Command on a Mac and Control elsewhere.
    cx.bind_keys([
        KeyBinding::new("secondary-k", Search, None),
        KeyBinding::new("secondary-,", OpenSettings, None),
        KeyBinding::new("secondary-1", OpenHome, None),
        KeyBinding::new("secondary-2", OpenStudio, None),
        KeyBinding::new("secondary-3", OpenCrew, None),
        KeyBinding::new("secondary-4", OpenDiscover, None),
        KeyBinding::new("secondary-5", OpenThreads, None),
        KeyBinding::new("secondary-6", OpenWorkflows, None),
        KeyBinding::new("secondary-7", OpenLibrary, None),
        KeyBinding::new("secondary-8", OpenUsage, None),
        KeyBinding::new("escape", CloseTopLayer, None),
    ]);

    let on = Installer { app, window };
    on.action::<Search>(cx, |this, window, cx| {
        if this.state.is_set_up() {
            this.toggle_command_palette(window, cx);
        }
    });
    on.place::<OpenHome>(cx, Place::Home);
    on.place::<OpenStudio>(cx, Place::Studio);
    on.place::<OpenThreads>(cx, Place::Threads);
    on.place::<OpenWorkflows>(cx, Place::Workflows);
    on.place::<OpenLibrary>(cx, Place::Library);
    on.place::<OpenUsage>(cx, Place::Usage);
    on.place::<OpenCrew>(cx, Place::Crew);
    on.place::<OpenDiscover>(cx, Place::Discover);
    on.place::<OpenSettings>(cx, Place::Settings);
    on.action::<CloseTopLayer>(cx, |this, _, _| {
        this.state.close_top_layer();
    });
}

struct Installer {
    app: WeakEntity<NomiBotApp>,
    window: AnyWindowHandle,
}

impl Installer {
    fn place<A: Action>(&self, cx: &mut App, place: Place) {
        self.action::<A>(cx, move |this, _, _| {
            if this.state.is_set_up() {
                this.state.open_place(place);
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
