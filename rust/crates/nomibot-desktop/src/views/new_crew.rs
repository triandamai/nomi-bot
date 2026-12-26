use gpui::{
    div, prelude::*, px, relative, AnyElement, Context, Div, FontWeight, IntoElement, SharedString,
    Window,
};
use gpui_component::input::Input;
use gpui_component::{Icon, IconName};
use nomibot_core::CrewBase;

use super::organization::section;
use crate::ds::blocks::nv_agent_shape;
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{
    nv_button, nv_card, NvButtonSize, NvButtonVariant, NvCardElevation, NvCardPadding,
};
use crate::ds::shapes::{AgentShapeName, AgentTone};
use crate::ds::shells::nv_scroll_y;
use crate::ds::tokens::{NomiTokens, R_MD, TEXT_CONTROL, TEXT_META};
use crate::new_crew::{Suggestion, SUGGESTIONS};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn open_new_crew(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let creating = self.state.new_crew.creating;
        self.state.open_new_crew();
        if !creating {
            self.fill_new_crew("", "", window, cx);
        }
    }

    fn fill_new_crew(
        &mut self,
        name: &str,
        purpose: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.new_crew_name_input.update(cx, |input, cx| {
            input.set_value(name.to_owned(), window, cx);
            input.focus(window, cx);
        });
        self.new_crew_purpose_input.update(cx, |input, cx| {
            input.set_value(purpose.to_owned(), window, cx);
        });
        cx.notify();
    }

    pub fn submit_new_crew(&mut self, cx: &mut Context<Self>) {
        let name = self.new_crew_name_input.read(cx).value().to_string();
        let purpose = self.new_crew_purpose_input.read(cx).value().to_string();
        if let Some(job) = self.state.start_new_crew(&name, &purpose) {
            cx.spawn(async move |this, cx| {
                let result = job.await.unwrap_or_else(|_| {
                    Err(nomibot_core::CoreError::runtime(
                        "Could not create this crew member. Try again.",
                        true,
                    ))
                });
                let _ = this.update(cx, |app, cx| {
                    app.state.finish_new_crew(result);
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    pub fn render_new_crew(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let form = &self.state.new_crew;

        let mut tones = div().flex().flex_wrap().justify_center().gap(px(8.0));
        for tone in AgentTone::ALL.iter().copied() {
            tones = tones.child(
                choice(format!("nc-tone-{}", tone.slug()), form.tone == tone, &t)
                    .rounded_full()
                    .child(
                        div()
                            .size(px(20.0))
                            .rounded_full()
                            .bg(tone.gradient_background()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.new_crew.tone = tone;
                        cx.notify();
                    })),
            );
        }
        let mut shapes = div().flex().flex_wrap().justify_center().gap(px(4.0));
        for shape in AgentShapeName::ALL.iter().copied() {
            shapes = shapes.child(
                choice(
                    format!("nc-shape-{}", shape.slug()),
                    form.shape == shape,
                    &t,
                )
                .rounded(px(R_MD))
                .child(nv_agent_shape(shape, form.tone, 24.0, true))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.new_crew.shape = shape;
                    cx.notify();
                })),
            );
        }

        let fields = div()
            .w_full()
            .max_w(px(480.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(field("Name", Input::new(&self.new_crew_name_input), &t))
            .child(field(
                "What should they help with?",
                Input::new(&self.new_crew_purpose_input),
                &t,
            ))
            .child(self.new_crew_base(&t, cx))
            .child(self.new_crew_model_row(&t, cx))
            .child(
                div().pt(px(6.0)).flex().justify_center().child(
                    nv_button(
                        "nc-create",
                        if form.creating {
                            "Creating…"
                        } else {
                            "Create crew member"
                        },
                        NvButtonVariant::Primary,
                        NvButtonSize::Md,
                        None,
                        None,
                        &t,
                    )
                    .when(form.creating, |button| button.opacity(0.6))
                    .on_click(cx.listener(|this, _, _, cx| this.submit_new_crew(cx))),
                ),
            );

        let mut suggestions = div().w_full().flex().flex_wrap().gap(px(12.0));
        for suggestion in &SUGGESTIONS {
            suggestions = suggestions.child(suggestion_card(suggestion, &t).on_click(cx.listener(
                move |this, _, window, cx| {
                    if this.state.new_crew.creating {
                        return;
                    }
                    this.state.new_crew.shape = suggestion.shape;
                    this.state.new_crew.tone = suggestion.tone;
                    this.fill_new_crew(suggestion.name, suggestion.purpose, window, cx);
                },
            )));
        }

        let content = div()
            .w_full()
            .max_w(px(920.0))
            .mx_auto()
            .px(px(28.0))
            .py(px(40.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(18.0))
            .child(nv_agent_shape(form.shape, form.tone, 76.0, true))
            .child(tones)
            .child(shapes)
            .child(fields)
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .pt(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(section("Suggestions", &t))
                    .child(suggestions),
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
                "new-crew-scroll",
                &self.new_crew_scroll,
                content,
            ))
    }

    fn new_crew_base(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let base = self.state.new_crew.base;
        let mut track = nv_segmented_track(t);
        for (id, label, value) in [
            ("nc-base-scout", "Scout picks", CrewBase::Scout),
            ("nc-base-general", "General", CrewBase::General),
        ] {
            track = track.child(
                nv_segmented_option(id, label, None, base == value, t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.state.new_crew.base = value;
                        cx.notify();
                    },
                )),
            );
        }
        field("Built on", track, t).child(
            div()
                .text_size(px(TEXT_META))
                .line_height(relative(1.5))
                .text_color(t.text_3)
                .child(match base {
                    CrewBase::Scout => {
                        "Scout reads your description and starts from the closest specialist, such as an engineer or a designer. Your description always comes first."
                    }
                    CrewBase::General => "Starts as a general helper and follows your description.",
                }),
        )
    }

    fn new_crew_model_row(&self, t: &NomiTokens, cx: &mut Context<Self>) -> AnyElement {
        let (provider, model) = self.state.new_crew_model();
        let label = if model.is_empty() {
            provider.label().to_owned()
        } else {
            format!("{} · {model}", provider.label())
        };
        div()
            .id("nc-model")
            .w_full()
            .h(px(44.0))
            .px(px(14.0))
            .rounded(px(R_MD))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .hover(|s| s.bg(t.surface_hover))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(12.0))
            .text_size(px(TEXT_CONTROL))
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.open_new_crew_model_picker();
                let provider = this.state.model_picker_provider;
                this.fetch_models_for_provider(provider, false, cx);
                cx.notify();
            }))
            .child(div().text_color(t.text_2).child("Model"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(t.text)
                    .child(label),
            )
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(px(13.0))
                    .text_color(t.text_3),
            )
            .into_any_element()
    }
}

fn choice(id: String, selected: bool, t: &NomiTokens) -> gpui::Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .p(px(4.0))
        .border_2()
        .border_color(if selected {
            t.accent
        } else {
            gpui::rgba(0x00000000).into()
        })
        .hover(|s| s.bg(t.surface_hover))
        .cursor_pointer()
}

pub fn field(label: &'static str, control: impl IntoElement, t: &NomiTokens) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(TEXT_META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_2)
                .child(label),
        )
        .child(control)
}

fn suggestion_card(suggestion: &Suggestion, t: &NomiTokens) -> gpui::Stateful<Div> {
    nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
        .id(suggestion.name)
        .flex_1()
        .min_w(px(200.0))
        .hover(|s| s.bg(t.surface_hover))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(nv_agent_shape(
            suggestion.shape,
            suggestion.tone,
            36.0,
            true,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(TEXT_CONTROL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(suggestion.name),
                )
                .child(
                    div()
                        .text_size(px(TEXT_META))
                        .line_height(relative(1.45))
                        .text_color(t.text_2)
                        .child(suggestion.summary),
                ),
        )
}
