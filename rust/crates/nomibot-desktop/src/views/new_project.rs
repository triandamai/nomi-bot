use gpui::{
    div, prelude::*, px, relative, AnyElement, Context, Div, FontWeight, IntoElement, Window,
};
use gpui_component::input::{Enter, Input};
use gpui_component::tooltip::Tooltip;
use gpui_component::IconName;

use super::new_crew::field;
use super::organization::button;
use crate::ds::blocks::{nv_mascot, nv_prompt_composer, nv_starter_chip};
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{nv_button, nv_choice_chip, NvButtonSize, NvButtonVariant};
use crate::ds::shells::nv_scroll_y;
use crate::ds::tokens::{CrewId, NomiTokens, R_LG, R_MD, TEXT_CONTROL, TEXT_META};
use crate::new_project::{
    home_folder, short_path, FilesFrom, StartChoice, CODE_KINDS, CREATIVE_KINDS,
};
use crate::NomiBotApp;

const IDEAS: [(CrewId, &str, &str); 4] = [
    (
        CrewId::Koda,
        "Make a small game",
        "A small game where a cup catches falling coffee beans.",
    ),
    (
        CrewId::Koda,
        "Build a website",
        "A one-page website for my cafe, with the menu and opening hours.",
    ),
    (
        CrewId::Sora,
        "Make slides",
        "Five slides that introduce my cafe to new customers.",
    ),
    (
        CrewId::Dana,
        "Write a document",
        "A one-page document that explains how we open the cafe each morning.",
    ),
];

impl NomiBotApp {
    pub fn open_new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let creating = self.state.new_project.creating;
        self.state.open_new_project();
        if creating {
            cx.notify();
            return;
        }
        self.clear_start_box(window, cx);
        self.new_project_about_input
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn clear_start_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [
            &self.new_project_about_input,
            &self.new_project_name_input,
            &self.new_project_repository_input,
        ] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    pub fn submit_new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_project_name_input.read(cx).value().to_string();
        let about = self.new_project_about_input.read(cx).value().to_string();
        self.state.new_project.repository =
            self.new_project_repository_input.read(cx).value().to_string();
        if let Some(job) = self.state.start_new_project(&name, &about) {
            cx.spawn_in(window, async move |this, cx| {
                let result = job.await.unwrap_or_else(|_| {
                    Err(nomibot_core::CoreError::runtime(
                        "Could not create this project. Try again.",
                        true,
                    ))
                });
                let _ = this.update_in(cx, move |app, window, cx| {
                    // Words that could not become work yet stay ready to send again.
                    let waiting = matches!(&result, Ok(started) if started.problem.is_some());
                    if result.is_ok() {
                        app.clear_start_box(window, cx);
                    }
                    if app.state.finish_new_project(result) {
                        app.project_input.update(cx, |input, cx| {
                            let words = if waiting { about.trim() } else { "" };
                            input.set_value(words.to_owned(), window, cx);
                            input.focus(window, cx);
                        });
                        app.workspace_scroll.scroll_to_bottom();
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn pick_project_folder(&mut self, cx: &mut Context<Self>) {
        self.pick_folder(cx, |state, path| state.choose_project_folder(path));
    }

    /// Opens the system's folder window, then hands over what was chosen.
    pub fn pick_folder(
        &mut self,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut crate::state::DesktopAppState, std::path::PathBuf) + 'static,
    ) {
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose folder".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |app, cx| {
                    if let Some(path) = paths.into_iter().next() {
                        done(&mut app.state, path);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// The box that starts a project, with its choices or ideas below it. Home and New project
    /// share it.
    pub fn start_box(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let form = &self.state.new_project;
        let kind = form.kind.and_then(|kind| {
            let mut all = CODE_KINDS.iter().chain(&CREATIVE_KINDS);
            all.find(|(known, _)| *known == kind).map(|(_, label)| *label)
        });
        let folder = match form.files {
            FilesFrom::NewFolder => "New folder",
            FilesFrom::ExistingFolder => "My folder",
            FilesFrom::Repository => "Git repository",
        };
        let mut tools = div().flex().flex_1().min_w_0().items_center().gap(px(8.0));
        for (id, label, choice) in [
            (
                "np-kind",
                format!("Type: {}", kind.unwrap_or("Nomi chooses")),
                StartChoice::Kind,
            ),
            ("np-folder", format!("Files: {folder}"), StartChoice::Folder),
        ] {
            let open = form.open == Some(choice);
            tools = tools.child(nv_choice_chip(id, label, None, open, t).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.state.new_project.open = (!open).then_some(choice);
                    cx.notify();
                },
            )));
        }
        let send = nv_button(
            "np-create",
            "",
            NvButtonVariant::Primary,
            NvButtonSize::Lg,
            Some(IconName::ArrowUp),
            None,
            t,
        )
        .when(form.creating, |button| button.opacity(0.6))
        .tooltip(|window, cx| Tooltip::new("Start").build(window, cx))
        .on_click(cx.listener(|this, _, window, cx| this.submit_new_project(window, cx)));
        let composer = nv_prompt_composer(
            form.creating,
            None,
            Input::new(&self.new_project_about_input)
                .appearance(false)
                .into_any_element(),
            tools.into_any_element(),
            send.into_any_element(),
            true,
            t,
        )
        .debug_selector(|| "start-box".into())
        .flex_shrink_0()
        // Enter sends. The field would add a line instead.
        .capture_action(cx.listener(|this, _: &Enter, window, cx| {
            this.submit_new_project(window, cx);
            cx.stop_propagation();
        }));

        let below = if form.creating {
            div()
                .text_size(px(TEXT_CONTROL))
                .text_color(t.text_2)
                .child(match form.files {
                    FilesFrom::Repository => "Copying the repository. This can take a few minutes.",
                    _ => "Getting your crew together…",
                })
        } else {
            match form.open {
                Some(StartChoice::Kind) => self.start_choices(self.new_project_kinds(t, cx), t),
                Some(StartChoice::Folder) => {
                    self.start_choices(self.new_project_folder(t, cx), t)
                }
                None => self.start_ideas(t, cx),
            }
        };
        div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(20.0))
            .child(composer)
            .child(below)
    }

    pub fn render_new_project(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let content = div()
            .w_full()
            .max_w(px(760.0))
            .mx_auto()
            .px(px(28.0))
            .pt(px(72.0))
            .pb(px(40.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(20.0))
            .child(nv_mascot(CrewId::Nomi, 56.0))
            .child(
                div()
                    .text_size(px(28.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child("What should we make?"),
            )
            .child(self.start_box(&t, cx));

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(nv_scroll_y(
                "new-project-scroll",
                &self.new_project_scroll,
                content,
            ))
    }

    /// Requests to start from. They fill the box, so nothing is sent before it is read.
    fn start_ideas(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let mut ideas = div()
            .flex()
            .flex_shrink_0()
            .flex_wrap()
            .justify_center()
            .gap(px(8.0));
        for (crew, label, request) in IDEAS {
            ideas = ideas.child(nv_starter_chip(label, crew, label, t).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.new_project_about_input.update(cx, |input, cx| {
                        input.set_value(request, window, cx);
                        input.focus(window, cx);
                    });
                    cx.notify();
                },
            )));
        }
        ideas
    }

    fn start_choices(&self, choices: Div, t: &NomiTokens) -> Div {
        choices
            .debug_selector(|| "start-choices".into())
            .w_full()
            .flex_shrink_0()
            .p(px(18.0))
            .rounded(px(R_LG))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
    }

    fn new_project_kinds(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let chosen = self.state.new_project.kind;
        let mut kinds = div().flex().flex_wrap().gap(px(8.0));
        let all = CODE_KINDS.iter().chain(&CREATIVE_KINDS);
        for (kind, label) in [(None, "Nomi chooses")]
            .into_iter()
            .chain(all.map(|(kind, label)| (Some(*kind), *label)))
        {
            let id = format!("np-kind-{label}");
            kinds = kinds.child(
                nv_choice_chip(id, label, None, chosen == kind, t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.state.new_project.kind = kind;
                        this.state.new_project.open = None;
                        cx.notify();
                    },
                )),
            );
        }
        field("What kind of project is it?", kinds, t).child(field(
            "Project name (optional)",
            Input::new(&self.new_project_name_input),
            t,
        ))
    }

    fn new_project_folder(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let form = &self.state.new_project;
        let mut places = nv_segmented_track(t);
        for (id, label, files) in [
            ("np-new-folder", "New folder", FilesFrom::NewFolder),
            (
                "np-existing-folder",
                "Use a folder I have",
                FilesFrom::ExistingFolder,
            ),
            ("np-repository", "Git repository", FilesFrom::Repository),
        ] {
            places = places.child(
                nv_segmented_option(id, label, None, form.files == files, t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.state.new_project.files = files;
                        cx.notify();
                    },
                )),
            );
        }
        let existing = form.files == FilesFrom::ExistingFolder;
        let chosen = if existing {
            &form.existing
        } else {
            &form.parent
        };
        let home = home_folder();
        let label = match chosen {
            Some(path) if existing => short_path(path, home.as_deref()),
            Some(path) => format!("In {}", short_path(path, home.as_deref())),
            None if existing => "No folder chosen yet".into(),
            None => "With Nomi's data".into(),
        };
        let hint = match form.files {
            FilesFrom::NewFolder => "Nomi makes a folder there, named after the project.",
            FilesFrom::ExistingFolder => "The whole crew can read and change the files in this folder. Choose one you trust: they also follow any instructions for AI helpers inside it.",
            FilesFrom::Repository => "Nomi copies it with the Git and sign-ins already on this computer. Nothing is sent back. Choose one you trust: the crew also follows any instructions for AI helpers inside it.",
        };
        field("Where should the files live?", places, t)
            .when(form.files == FilesFrom::Repository, |fields| {
                fields.child(Input::new(&self.new_project_repository_input))
            })
            .child(self.folder_row(label, chosen.is_some(), t, cx))
            .child(
                div()
                    .text_size(px(TEXT_META))
                    .line_height(relative(1.5))
                    .text_color(t.text_2)
                    .child(hint),
            )
    }

    fn folder_row(
        &self,
        label: String,
        chosen: bool,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .w_full()
            .min_h(px(44.0))
            .px(px(14.0))
            .rounded(px(R_MD))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(TEXT_CONTROL))
                    .text_color(if chosen { t.text } else { t.text_2 })
                    .child(label),
            )
            .child(
                button(
                    "np-pick-folder",
                    if chosen { "Change" } else { "Choose folder" },
                    NvButtonVariant::Secondary,
                    None,
                    t,
                )
                .on_click(cx.listener(|this, _, _, cx| this.pick_project_folder(cx))),
            )
            .into_any_element()
    }
}
