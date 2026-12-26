use gpui::{
    div, prelude::*, px, relative, AnyElement, Context, Div, FontWeight, IntoElement, Window,
};
use gpui_component::input::Input;

use super::new_crew::field;
use super::organization::{actions, button};
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{nv_button, nv_choice_chip, NvButtonSize, NvButtonVariant};
use crate::ds::shells::nv_scroll_y;
use crate::ds::tokens::{NomiTokens, R_MD, TEXT_CONTROL, TEXT_META, TEXT_TITLE};
use crate::new_project::{home_folder, short_path, FilesFrom, CODE_KINDS, CREATIVE_KINDS};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn open_new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let creating = self.state.new_project.creating;
        self.state.open_new_project();
        if creating {
            cx.notify();
            return;
        }
        for input in [
            &self.new_project_name_input,
            &self.new_project_repository_input,
        ] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.new_project_about_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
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
                let _ = this.update_in(cx, |app, window, cx| {
                    if app.state.finish_new_project(result) {
                        // What they already wrote is the first thing to ask the crew for.
                        app.project_input.update(cx, |input, cx| {
                            input.set_value(about.trim().replace('\n', " "), window, cx);
                            input.focus(window, cx);
                        });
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

    pub fn render_new_project(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let form = &self.state.new_project;
        let code = form.kind.is_code();

        let mut families = nv_segmented_track(&t);
        for (id, label, kinds, selected) in [
            ("np-code", "Code", &CODE_KINDS, code),
            ("np-creative", "Creative", &CREATIVE_KINDS, !code),
        ] {
            let first = kinds[0].0;
            families = families.child(nv_segmented_option(id, label, None, selected, &t).on_click(
                cx.listener(move |this, _, _, cx| {
                    if !selected {
                        this.state.new_project.kind = first;
                    }
                    cx.notify();
                }),
            ));
        }
        let mut kinds = div().flex().flex_wrap().gap(px(8.0));
        for (kind, label) in if code { CODE_KINDS } else { CREATIVE_KINDS } {
            kinds = kinds.child(
                nv_choice_chip(
                    format!("np-kind-{}", kind.label()),
                    label,
                    None,
                    form.kind == kind,
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.new_project.kind = kind;
                    cx.notify();
                })),
            );
        }

        let content = div()
            .w_full()
            .max_w(px(560.0))
            .mx_auto()
            .px(px(28.0))
            .py(px(40.0))
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .text_size(px(TEXT_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child("New project"),
            )
            .child(field("What kind of project is it?", families, &t).child(kinds))
            .child(field(
                "What should it be?",
                Input::new(&self.new_project_about_input),
                &t,
            ))
            .child(field(
                "Project name",
                Input::new(&self.new_project_name_input),
                &t,
            ))
            .child(self.new_project_folder(&t, cx))
            .child(
                div()
                    .text_size(px(TEXT_META))
                    .line_height(relative(1.5))
                    .text_color(t.text_2)
                    .child(if code {
                        "An engineer, a QA engineer, and a reviewer join this project."
                    } else {
                        "The Studio crew joins this project: writers, designers, and a reviewer."
                    }),
            )
            .child(
                actions()
                    .child(
                        nv_button(
                            "np-create",
                            match (form.creating, form.files) {
                                (false, _) => "Create project",
                                (true, FilesFrom::Repository) => "Copying the repository…",
                                (true, _) => "Creating…",
                            },
                            NvButtonVariant::Primary,
                            NvButtonSize::Md,
                            None,
                            None,
                            &t,
                        )
                        .when(form.creating, |button| button.opacity(0.6))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.submit_new_project(window, cx)),
                        ),
                    )
                    .child(
                        nv_button(
                            "np-cancel",
                            "Cancel",
                            NvButtonVariant::Ghost,
                            NvButtonSize::Md,
                            None,
                            None,
                            &t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.open_organization(this.state.organization.tab);
                            cx.notify();
                        })),
                    ),
            );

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
