mod ds;
mod home;
mod library;
mod navigation;
mod new_crew;
mod new_project;
mod organization;
mod permissions;
mod profile;
mod projects;
mod shortcuts;
mod state;
mod threads;
mod usage;
mod workflows;
mod views;
mod web_view;
mod workspace;

use ds::assets::NomiAssets;
use ds::shells::nv_app_shell;
use ds::tokens::{apply_nomi_theme, NomiTokens};
use gpui::{
    div, prelude::*, px, size, AnyWindowHandle, App, Application, Bounds, Context, Entity,
    IntoElement, ListAlignment, ListState, Render, ScrollHandle, Subscription, Window,
    WindowBounds, WindowOptions,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{Root, TitleBar};
use organization::OrganizationDialog;
use permissions::{open_system_settings, ComputerPermissionKind};
use state::{DesktopAppState, NavPage};
use std::time::Duration;

pub struct NomiBotApp {
    pub state: DesktopAppState,
    pub name_input: Entity<InputState>,
    pub composer: Entity<InputState>,
    pub sidebar_search_input: Entity<InputState>,
    pub thread_search_input: Entity<InputState>,
    pub library_search_input: Entity<InputState>,
    pub workflow_name_input: Entity<InputState>,
    pub workflow_time_input: Entity<InputState>,
    /// One for each step of the workflow being written.
    pub workflow_step_inputs: Vec<Entity<InputState>>,
    pub command_search_input: Entity<InputState>,
    pub new_crew_name_input: Entity<InputState>,
    pub new_crew_purpose_input: Entity<InputState>,
    pub new_project_name_input: Entity<InputState>,
    pub new_project_about_input: Entity<InputState>,
    pub new_project_repository_input: Entity<InputState>,
    pub project_input: Entity<InputState>,
    pub plan_step_input: Entity<InputState>,
    pub tool_name_input: Entity<InputState>,
    pub tool_url_input: Entity<InputState>,
    pub memory_input: Entity<InputState>,
    pub provider_model_input: Entity<InputState>,
    pub provider_key_input: Entity<InputState>,
    pub org_work_input: Entity<InputState>,
    pub org_brief_input: Entity<InputState>,
    pub org_search_input: Entity<InputState>,
    pub org_dialog_input: Entity<InputState>,
    pub home_scroll: ScrollHandle,
    pub threads_scroll: ScrollHandle,
    pub workflows_scroll: ScrollHandle,
    pub library_scroll: ScrollHandle,
    pub usage_scroll: ScrollHandle,
    pub member_scroll: ScrollHandle,
    pub new_crew_scroll: ScrollHandle,
    pub new_project_scroll: ScrollHandle,
    pub workspace_scroll: ScrollHandle,
    pub slides_scroll: ScrollHandle,
    pub changes_input: Entity<InputState>,
    /// Kept when another project opens.
    pub chat_width: f32,
    /// Where a drag of the bar began, and the width then.
    pub chat_drag: Option<(f32, f32)>,
    pub split_focus: gpui::FocusHandle,
    #[cfg(target_os = "macos")]
    pub web_view: Option<(web_view::WebTarget, Entity<gpui_component::webview::WebView>)>,
    pub run_scroll: gpui::UniformListScrollHandle,
    pub organization_scroll: ScrollHandle,
    pub showcase_list: ListState,
    pub chat_list: ListState,
    pub last_chat_key: String,
    pub ds_scroll: ScrollHandle,
    pub plugins_scroll: ScrollHandle,
    pub console_scroll: ScrollHandle,
    pub inspector_scroll: ScrollHandle,
    pub agent_setup_scroll: ScrollHandle,
    pub permission_overlay: Option<AnyWindowHandle>,
    /// The page drawn last, to notice when another one opens.
    shown_page: Option<NavPage>,
    _subscriptions: Vec<Subscription>,
}

impl NomiBotApp {
    fn new(state: DesktopAppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name_placeholder = state.profile.copy().name_placeholder;
        let name_input = cx.new(|cx| {
            let input = InputState::new(window, cx).placeholder(name_placeholder);
            if !state.profile.is_ready() {
                input.focus(window, cx);
            }
            input
        });
        let composer = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Ask Nomi anything, attach context, or describe a task to run…")
        });
        let workflow_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Monday sales email"));
        let workflow_time_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("08:00"));
        let save_on_enter = |this: &mut Self, _, ev: &InputEvent, cx: &mut Context<Self>| {
            if matches!(ev, InputEvent::PressEnter { secondary: false }) {
                this.save_workflow(cx);
            }
        };
        let sub_workflow_time = cx.subscribe(&workflow_time_input, save_on_enter);
        let sub_workflow_name =
            cx.subscribe(&workflow_name_input, save_on_enter);
        let thread_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search threads"));
        let library_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search your crew"));
        let sidebar_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let command_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Jump to a page, crew member, or /ds…")
        });
        let new_crew_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("e.g. Koda"));
        let new_crew_purpose_input = cx.new(|cx| {
            InputState::new(window, cx)
                .auto_grow(2, 6)
                .placeholder("Plan trips, compare options, or help with everyday work.")
        });
        let new_project_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Nomi picks one if you leave this empty"));
        let project_input = cx.new(|cx| {
            InputState::new(window, cx)
                .auto_grow(2, 6)
                .placeholder("Ask for a change or a new idea")
        });
        let changes_input = cx.new(|cx| {
            InputState::new(window, cx)
                .auto_grow(3, 8)
                .placeholder("Say what should be different")
        });
        let plan_step_input = cx.new(|cx| InputState::new(window, cx).placeholder("Add a step"));
        let new_project_repository_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://github.com/name/project")
        });
        let new_project_about_input = cx.new(|cx| {
            InputState::new(window, cx)
                .auto_grow(3, 8)
                .placeholder("Say it in your own words, then press Enter")
        });
        let tool_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("tool_slug (e.g. fetch_ip)"));
        let tool_url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://api.example.com/data?q={query}")
        });
        let memory_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Save a preference, fact, or goal…")
        });
        let provider_model_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Model ID (optional, uses preset default)")
        });
        let provider_key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Paste API key (saved in OS credential manager)")
                .masked(true)
        });
        let org_work_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Describe the work, e.g. Write a launch article")
        });
        let org_brief_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Describe it: subject, audience, and tone")
        });
        let org_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search saved crews"));
        let org_dialog_input = cx.new(|cx| InputState::new(window, cx));
        let org_subscriptions = [
            cx.subscribe_in(&org_work_input, window, |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { secondary: false } = ev {
                    this.submit_organization_work(window, cx);
                }
            }),
            cx.subscribe_in(&org_brief_input, window, |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { secondary: false } = ev {
                    this.submit_organization_brief(window, cx);
                }
            }),
            cx.subscribe(&org_search_input, |this, input, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.state.organization.catalog_search = input.read(cx).value().to_string();
                    this.state.refresh_organization();
                    cx.notify();
                }
            }),
            cx.subscribe(&org_dialog_input, |this, _, ev: &InputEvent, cx| {
                // Removing always takes a deliberate click.
                if matches!(ev, InputEvent::PressEnter { secondary: false })
                    && this.state.organization.dialog != Some(OrganizationDialog::RemoveOrganization)
                {
                    this.submit_organization_dialog(cx);
                }
            }),
        ];
        let sub_name = cx.subscribe(&name_input, |this, _, ev: &InputEvent, cx| match ev {
            InputEvent::Change => {
                this.state.profile.error_message = None;
                cx.notify();
            }
            InputEvent::PressEnter { secondary: false } => this.submit_name(cx),
            _ => {}
        });

        let sub_composer =
            cx.subscribe_in(&composer, window, |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { secondary: false } = ev {
                    this.submit_composer(window, cx);
                }
            });

        let sub_search =
            cx.subscribe(&sidebar_search_input, |this, state, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.state.sidebar_search = state.read(cx).value().to_string();
                    cx.notify();
                }
            });

        let sub_threads =
            cx.subscribe(&thread_search_input, |this, state, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.state.threads.search = state.read(cx).value().to_string();
                    cx.notify();
                }
            });

        let sub_library =
            cx.subscribe(&library_search_input, |this, state, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.state.library.search = state.read(cx).value().to_string();
                    cx.notify();
                }
            });

        let sub_cmd =
            cx.subscribe(&command_search_input, |this, state, ev: &InputEvent, cx| {
                match ev {
                    InputEvent::Change => {
                        this.state.command_query = state.read(cx).value().to_string();
                    }
                    InputEvent::PressEnter { secondary: false } => {
                        this.state.open_first_found_page();
                    }
                    _ => return,
                }
                cx.notify();
            });

        let sub_memory =
            cx.subscribe_in(&memory_input, window, |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { secondary: false } = ev {
                    this.submit_memory(window, cx);
                }
            });

        let sub_new_crew = cx.subscribe(&new_crew_name_input, |this, _, ev: &InputEvent, cx| {
            if let InputEvent::PressEnter { secondary: false } = ev {
                this.submit_new_crew(cx);
            }
        });
        // Enter starts a new line here, so creating needs Command or Control as well.
        let sub_new_crew_purpose =
            cx.subscribe(&new_crew_purpose_input, |this, _, ev: &InputEvent, cx| {
                if let InputEvent::PressEnter { secondary: true } = ev {
                    this.submit_new_crew(cx);
                }
            });

        let sub_new_project = cx.subscribe_in(
            &new_project_name_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { secondary: false } = ev {
                    this.submit_new_project(window, cx);
                }
            },
        );
        let sub_new_project_repository = cx.subscribe_in(
            &new_project_repository_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { secondary: false } = ev {
                    this.submit_new_project(window, cx);
                }
            },
        );
        let sub_plan_step =
            cx.subscribe_in(&plan_step_input, window, |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { secondary: false } = ev {
                    this.submit_plan_step(window, cx);
                }
            });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let ok = this.update(cx, |app, cx| {
                    if app.state.poll_project_run() {
                        app.scroll_console();
                        cx.notify();
                    }
                    if app.state.drain_streams() {
                        cx.notify();
                    }
                });
                if ok.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            state,
            name_input,
            composer,
            sidebar_search_input,
            thread_search_input,
            library_search_input,
            workflow_name_input,
            workflow_time_input,
            workflow_step_inputs: vec![],
            command_search_input,
            new_crew_name_input,
            new_crew_purpose_input,
            new_project_name_input,
            new_project_about_input,
            new_project_repository_input,
            project_input,
            plan_step_input,
            tool_name_input,
            tool_url_input,
            memory_input,
            provider_model_input,
            provider_key_input,
            org_work_input,
            org_brief_input,
            org_search_input,
            org_dialog_input,
            home_scroll: ScrollHandle::new(),
            threads_scroll: ScrollHandle::new(),
            workflows_scroll: ScrollHandle::new(),
            library_scroll: ScrollHandle::new(),
            usage_scroll: ScrollHandle::new(),
            member_scroll: ScrollHandle::new(),
            new_crew_scroll: ScrollHandle::new(),
            new_project_scroll: ScrollHandle::new(),
            workspace_scroll: ScrollHandle::new(),
            slides_scroll: ScrollHandle::new(),
            changes_input,
            chat_width: 400.0,
            chat_drag: None,
            split_focus: cx.focus_handle(),
            #[cfg(target_os = "macos")]
            web_view: None,
            run_scroll: gpui::UniformListScrollHandle::new(),
            organization_scroll: ScrollHandle::new(),
            showcase_list: ListState::new(0, ListAlignment::Top, px(220.0)),
            chat_list: ListState::new(0, ListAlignment::Bottom, px(220.0)),
            last_chat_key: String::new(),
            ds_scroll: ScrollHandle::new(),
            plugins_scroll: ScrollHandle::new(),
            console_scroll: ScrollHandle::new(),
            inspector_scroll: ScrollHandle::new(),
            agent_setup_scroll: ScrollHandle::new(),
            permission_overlay: None,
            shown_page: None,
            _subscriptions: vec![
                sub_name,
                sub_composer,
                sub_search,
                sub_threads,
                sub_library,
                sub_workflow_name,
                sub_workflow_time,
                sub_cmd,
                sub_memory,
                sub_new_crew,
                sub_new_crew_purpose,
                sub_new_project,
                sub_new_project_repository,
                sub_plan_step,
            ]
            .into_iter()
            .chain(org_subscriptions)
            .collect(),
        }
    }

    pub fn submit_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        self.composer
            .update(cx, |s, cx| s.set_value("", window, cx));
        if self.state.active_page == NavPage::ShowcaseSession {
            let atts: Vec<String> = self
                .state
                .composer_attachments
                .drain(..)
                .map(|a| a.name)
                .collect();
            self.state
                .showcase_extra_messages
                .push((text.trim().to_owned(), atts));
            self.state.show_all_showcase_turns();
            let total = self.state.showcase_total_turns();
            self.showcase_list.reset(total);
            self.showcase_list
                .scroll_to_reveal_item(total.saturating_sub(1));
        } else {
            self.state.send_chat_message(text);
        }
        cx.notify();
    }

    pub fn toggle_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.command_palette_open = !self.state.command_palette_open;
        if self.state.command_palette_open {
            self.state.command_query.clear();
            self.command_search_input.update(cx, |s, cx| {
                s.set_value("", window, cx);
                s.focus(window, cx);
            });
        }
        cx.notify();
    }

    pub fn open_model_picker_dialog(&mut self, cx: &mut Context<Self>) {
        self.state.open_model_picker();
        let prov = self.state.model_picker_provider;
        self.fetch_models_for_provider(prov, false, cx);
        cx.notify();
    }

    pub fn pick_composer_attachments(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach files".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update(cx, |app, cx| {
                    app.state.add_file_attachments(paths);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn fetch_models_for_provider(
        &mut self,
        provider: state::ModelPickerProvider,
        force: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.state.should_fetch_model_catalog(provider, force) {
            return;
        }
        self.state
            .model_picker_cache
            .insert(provider, state::ModelFetchState::Loading);
        cx.notify();

        let runtime = self.state.runtime.clone();
        let api_params = match provider {
            state::ModelPickerProvider::Api(kind) => Some(self.state.api_provider_fetch_params(kind)),
            state::ModelPickerProvider::Cli(_) => None,
        };

        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    match provider {
                        state::ModelPickerProvider::Cli(flavor) => {
                            nomibot_agent::fetch_cli_models(flavor).await
                        }
                        state::ModelPickerProvider::Api(kind) => {
                            let (base_url, api_key) = api_params.unwrap_or_default();
                            nomibot_agent::fetch_api_models(kind, &base_url, api_key.as_deref())
                                .await
                        }
                    }
                })
                .await
                .unwrap_or_else(|e| Err(format!("Model fetch failed: {e}")));

            let _ = this.update(cx, |app, cx| {
                let next = match result {
                    Ok(models) if !models.is_empty() => state::ModelFetchState::Loaded(models),
                    Ok(_) => state::ModelFetchState::Error(format!(
                        "{} returned no available models.",
                        provider.label()
                    )),
                    Err(err) => state::ModelFetchState::Error(err),
                };
                app.state.model_picker_cache.insert(provider, next);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_permission_guide(
        &mut self,
        kind: ComputerPermissionKind,
        cx: &mut Context<Self>,
    ) {
        self.state.permissions.active_guide = Some(kind);
        open_system_settings(kind);

        #[cfg(target_os = "macos")]
        {
            use gpui::{point, WindowBackgroundAppearance, WindowKind};
            use permissions::{
                compute_overlay_origin_for_settings_window, find_system_settings_window_rect,
                sync_overlay_window_appearance_and_position,
            };
            use views::permissions::{
                PermissionGuideOverlay, PERMISSION_OVERLAY_HEIGHT, PERMISSION_OVERLAY_WIDTH,
            };

            if let Some(existing) = self.permission_overlay.take() {
                let _ = existing.update(cx, |_, window, _| {
                    window.remove_window();
                });
            }

            let app_path = self.state.permissions.app_path.clone();
            let overlay_size = size(px(PERMISSION_OVERLAY_WIDTH), px(PERMISSION_OVERLAY_HEIGHT));
            let origin = if let Some(settings) = find_system_settings_window_rect() {
                let (x, y) = compute_overlay_origin_for_settings_window(
                    settings,
                    PERMISSION_OVERLAY_WIDTH,
                    PERMISSION_OVERLAY_HEIGHT,
                );
                point(px(x), px(y))
            } else {
                cx.primary_display()
                    .map(|d| {
                        let b = d.bounds();
                        let x = b.origin.x + (b.size.width - overlay_size.width) * 0.58;
                        let y = b.origin.y + (b.size.height - overlay_size.height) * 0.62;
                        point(x, y)
                    })
                    .unwrap_or_else(|| point(px(580.0), px(260.0)))
            };
            let bounds = Bounds::new(origin, overlay_size);

            if let Ok(handle) = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: None,
                    focus: false,
                    show: true,
                    kind: WindowKind::PopUp,
                    is_movable: true,
                    is_resizable: false,
                    window_background: WindowBackgroundAppearance::Transparent,
                    ..Default::default()
                },
                |_, cx| cx.new(|cx| PermissionGuideOverlay::new(kind, app_path, cx)),
            ) {
                self.permission_overlay = Some(handle.into());
                sync_overlay_window_appearance_and_position(
                    PERMISSION_OVERLAY_WIDTH,
                    PERMISSION_OVERLAY_HEIGHT,
                );
            }
        }

        cx.notify();
    }

    pub fn close_permission_guide(&mut self, cx: &mut Context<Self>) {
        self.state.permissions.active_guide = None;
        if let Some(existing) = self.permission_overlay.take() {
            let _ = existing.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }
}

impl Render for NomiBotApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.state.profile.is_ready() {
            return self.render_welcome(cx).into_any_element();
        }
        if !self.state.permissions.completed {
            return self.render_permissions_screen(window, cx).into_any_element();
        }
        if !self.state.agent_setup_completed {
            return self.render_agent_setup_screen(window, cx).into_any_element();
        }

        #[cfg(target_os = "macos")]
        self.sync_web_view(window, cx);

        let page = self.state.active_page;
        let opened = self.shown_page.replace(page) != Some(page);
        if opened && matches!(page, NavPage::Home | NavPage::NewProject | NavPage::Threads | NavPage::Library) {
            // Typing works right away, however the page was opened.
            cx.defer_in(window, move |this, window, cx| {
                let input = match page {
                    NavPage::Threads => &this.composer,
                    NavPage::Library => &this.library_search_input,
                    _ => &this.new_project_about_input,
                };
                input.update(cx, |input, cx| input.focus(window, cx));
            });
        }

        let t = NomiTokens::for_mode(self.state.dark_mode);
        let stage = match self.state.active_page {
            NavPage::Home => self.render_home_stage(cx).into_any_element(),
            NavPage::NewCrew => self.render_new_crew(cx).into_any_element(),
            NavPage::NewProject => self.render_new_project(cx).into_any_element(),
            NavPage::Project => self.render_workspace(window, cx).into_any_element(),
            NavPage::ShowcaseSession => self.render_showcase_session(cx).into_any_element(),
            NavPage::Threads | NavPage::Chats | NavPage::Channels => {
                self.render_chat_stage(window, cx).into_any_element()
            }
            NavPage::WorkspaceHub
            | NavPage::Scout
            | NavPage::Plugins
            | NavPage::Host => self.render_workspace_hub(window, cx).into_any_element(),
            NavPage::Workflows => self.render_workflows_stage(cx).into_any_element(),
            NavPage::Library => self.render_library(cx).into_any_element(),
            NavPage::Usage => self.render_usage(cx).into_any_element(),
            NavPage::DesignSystem => self.render_ds_gallery(cx).into_any_element(),
            NavPage::Organization | NavPage::Discover => self.render_organization(cx).into_any_element(),
        };

        let rail = if page == NavPage::Threads {
            Some(self.render_threads(cx))
        } else {
            self.state.crew_list_visible().then(|| self.render_rail(cx))
        };
        let right_panel = if self.state.console_open {
            Some(self.render_console_panel(cx))
        } else if self.state.inspector_open {
            Some(self.render_inspector(cx))
        } else {
            None
        };

        let mut root = div()
            .relative()
            .size_full()
            .bg(t.rail)
            .flex()
            .flex_col()
            .child(self.render_titlebar(window, cx))
            .child(nv_app_shell(
                self.render_spine(window, cx),
                rail,
                stage,
                right_panel,
                self.state.active_page != NavPage::Project,
                &t,
            ));

        for overlay in self.render_overlays(cx) {
            root = root.child(overlay);
        }
        root.into_any_element()
    }
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("info".parse().unwrap()),
        )
        .init();

    Application::new()
        .with_assets(NomiAssets)
        .run(|cx: &mut App| {
            gpui_component::init(cx);
            apply_nomi_theme(true, None, cx);

            let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
            let mut app = None;
            let window = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitleBar::title_bar_options()),
                    window_min_size: Some(size(px(940.0), px(620.0))),
                    ..Default::default()
                },
                |window, cx| {
                    let view = cx.new(|cx| NomiBotApp::new(DesktopAppState::boot(), window, cx));
                    app = Some(view.clone());
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .expect("failed to open NomiBot window");
            if let Some(app) = app {
                // Projects someone started must not keep running after Nomi closes.
                let engine = app.read(cx).state.engine.clone();
                cx.on_app_quit(move |_| {
                    engine.stop_all_project_runs();
                    async {}
                })
                .detach();
                shortcuts::install(app.downgrade(), window.into(), cx);
            }
        });
}

#[cfg(test)]
#[path = "window_tests.rs"]
mod window_tests;
