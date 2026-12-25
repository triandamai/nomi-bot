use gpui::{
    div, point, prelude::*, px, relative, rgba, BoxShadow, Context, Div, FontWeight, Hsla,
    IntoElement, Window,
};
use gpui_component::input::Input;
use gpui_component::{IconName, TitleBar};

use crate::ds::blocks::nv_mascot;
use crate::ds::primitives::{nv_button, nv_dialog_overlay, NvButtonSize, NvButtonVariant};
use crate::ds::tokens::{CrewId, NomiTokens, R_MD, R_PILL, TEXT_META};
use crate::profile::{current_time_ms, Copy, LegalModalKind};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn submit_name(&mut self, cx: &mut Context<Self>) {
        let name = self.name_input.read(cx).value().to_string();
        if self.state.profile.save(&name, current_time_ms()) {
            self.state.persist_profile();
            self.state.refresh_permissions();
        }
        cx.notify();
    }

    /// Opens the welcome screen again to change the name. Nothing else changes.
    pub fn change_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_permission_guide(cx);
        self.state.command_palette_open = false;
        self.state.profile.start_editing();
        let name = self
            .state
            .profile
            .profile
            .as_ref()
            .map(|p| p.display_name.clone())
            .unwrap_or_default();
        self.name_input.update(cx, |input, cx| {
            input.set_value(name, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn toggle_locale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.profile.toggle_locale();
        self.state.persist_locale();
        let placeholder = self.state.profile.copy().name_placeholder;
        self.name_input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
        });
        cx.notify();
    }

    pub fn render_welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let copy = self.state.profile.copy();
        let editing = self.state.profile.editing;

        let aura_layer = render_welcome_aura(&t);

        let titlebar = TitleBar::new().bg(rgba(0x00000000)).border_b_0();

        let header = div()
            .w_full()
            .px(px(28.0))
            .pt(px(12.0))
            .pb(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .child(nv_mascot(CrewId::Nomi, 22.0))
                    .child(
                        div()
                            .text_size(px(14.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child("Nomi"),
                    ),
            )
            .child(
                div()
                    .id("welcome-lang-toggle")
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .text_size(px(TEXT_META))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text_2)
                    .cursor_pointer()
                    .hover(|s| s.bg(t.surface_hover).text_color(t.text))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_locale(window, cx);
                    }))
                    .child(copy.lang_toggle),
            );

        let form = self.render_name_form(&t, copy, editing, cx);

        let mut footer = div()
            .w_full()
            .pb(px(28.0))
            .px(px(24.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(16.0));

        if !editing {
            let crew_showcase = [
                CrewId::Koda,
                CrewId::Dana,
                CrewId::Kala,
                CrewId::Sora,
                CrewId::Rena,
            ];
            let mut pills = div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(8.0));
            for crew in crew_showcase {
                pills = pills.child(
                    div()
                        .h(px(30.0))
                        .px(px(11.0))
                        .rounded(px(R_PILL))
                        .bg(t.surface)
                        .border_1()
                        .border_color(t.border)
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(nv_mascot(crew, 15.0))
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_2)
                                .child(crew.display_name()),
                        ),
                );
            }
            footer = footer.child(pills);
        }

        footer = footer.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(18.0))
                .child(
                    div()
                        .id("welcome-terms")
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .text_color(t.text_3)
                        .hover(|s| s.text_color(t.text_2))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.profile.legal_modal = Some(LegalModalKind::Terms);
                            cx.notify();
                        }))
                        .child(copy.terms_label),
                )
                .child(
                    div()
                        .id("welcome-privacy")
                        .cursor_pointer()
                        .text_size(px(11.5))
                        .text_color(t.text_3)
                        .hover(|s| s.text_color(t.text_2))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.profile.legal_modal = Some(LegalModalKind::Privacy);
                            cx.notify();
                        }))
                        .child(copy.privacy_label),
                ),
        );

        let foreground = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(titlebar)
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .px(px(24.0))
                    .child(div().w_full().max_w(px(380.0)).child(form)),
            )
            .child(footer);

        let mut root = div()
            .relative()
            .size_full()
            .bg(t.bg)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(aura_layer)
            .child(foreground);

        if let Some(kind) = self.state.profile.legal_modal {
            let (title, body_text) = match kind {
                LegalModalKind::Terms => (copy.terms_title, copy.terms_body),
                LegalModalKind::Privacy => (copy.privacy_title, copy.privacy_body),
            };
            let modal_body = div()
                .text_size(px(13.5))
                .line_height(relative(1.55))
                .text_color(t.text_2)
                .child(body_text)
                .into_any_element();

            let footer_btn = nv_button(
                "welcome-legal-ok",
                copy.close_label,
                NvButtonVariant::Primary,
                NvButtonSize::Sm,
                None,
                None,
                &t,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.profile.legal_modal = None;
                cx.notify();
            }))
            .into_any_element();

            let close_x = nv_button(
                "welcome-legal-x",
                "",
                NvButtonVariant::Ghost,
                NvButtonSize::Sm,
                Some(IconName::Close),
                None,
                &t,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.profile.legal_modal = None;
                cx.notify();
            }))
            .into_any_element();

            root = root.child(nv_dialog_overlay(
                title,
                None,
                460.0,
                modal_body,
                Some(footer_btn),
                close_x,
                &t,
            ));
        }

        root
    }

    fn render_name_form(
        &self,
        t: &NomiTokens,
        copy: Copy,
        editing: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let error = self.state.profile.error_message;
        let accent_hover = Hsla {
            l: (t.accent.l + if t.dark { 0.04 } else { -0.04 }).clamp(0.0, 1.0),
            ..t.accent
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(div().mb(px(18.0)).child(nv_mascot(CrewId::Nomi, 38.0)))
            .child(
                div()
                    .text_size(px(24.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child(if editing { copy.edit_title } else { copy.title }),
            )
            .child(
                div()
                    .mt(px(8.0))
                    .mb(px(24.0))
                    .text_size(px(13.5))
                    .line_height(relative(1.5))
                    .text_color(t.text_2)
                    .child(copy.subtitle),
            )
            .child(
                div()
                    .mb(px(6.0))
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text_2)
                    .child(copy.name_label),
            )
            .child(
                div()
                    .w_full()
                    .h(px(44.0))
                    .px(px(12.0))
                    .rounded(px(R_MD))
                    .bg(t.bg)
                    .border_1()
                    .border_color(if error.is_some() {
                        t.danger
                    } else {
                        t.border_strong
                    })
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.name_input).appearance(false)),
                    ),
            )
            .when_some(error, |d, error| {
                d.child(
                    div()
                        .mt(px(6.0))
                        .text_size(px(TEXT_META))
                        .text_color(t.danger)
                        .child(error),
                )
            })
            .child(
                div()
                    .id("welcome-continue")
                    .mt(px(14.0))
                    .w_full()
                    .h(px(44.0))
                    .rounded(px(R_MD))
                    .bg(t.accent)
                    .hover(move |s| s.bg(accent_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, _, cx| this.submit_name(cx)))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.accent_ink)
                            .child(if editing { copy.save } else { copy.cta }),
                    ),
            )
            .when(editing, |d| {
                d.child(
                    div().mt(px(10.0)).flex().justify_center().child(
                        nv_button(
                            "welcome-cancel",
                            copy.cancel,
                            NvButtonVariant::Ghost,
                            NvButtonSize::Sm,
                            None,
                            None,
                            t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.profile.cancel_editing();
                            cx.notify();
                        })),
                    ),
                )
            })
    }
}

fn aura_orb(color: Hsla, diameter: f32) -> Div {
    div()
        .w(px(diameter))
        .h(px(diameter))
        .rounded_full()
        .bg(Hsla { a: 0.0, ..color })
        .shadow(vec![BoxShadow {
            color,
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(160.0),
            spread_radius: px(70.0),
        }])
}

fn render_welcome_aura(t: &NomiTokens) -> Div {
    let alpha_scale = if t.dark { 0.24 } else { 0.20 };
    let tl = Hsla {
        a: alpha_scale,
        ..t.aura_1
    };
    let tr = Hsla {
        a: alpha_scale * 0.9,
        ..t.aura_2
    };
    let bl = Hsla {
        a: alpha_scale * 0.78,
        ..t.aura_3
    };
    let br = Hsla {
        a: alpha_scale * 0.92,
        ..t.aura_4
    };

    div()
        .absolute()
        .top_0()
        .right_0()
        .bottom_0()
        .left_0()
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top(px(-200.0))
                .left(px(-140.0))
                .child(aura_orb(tl, 320.0)),
        )
        .child(
            div()
                .absolute()
                .top(px(-190.0))
                .right(px(-140.0))
                .child(aura_orb(tr, 320.0)),
        )
        .child(
            div()
                .absolute()
                .bottom(px(-210.0))
                .left(px(-120.0))
                .child(aura_orb(bl, 340.0)),
        )
        .child(
            div()
                .absolute()
                .bottom(px(-200.0))
                .right(px(-130.0))
                .child(aura_orb(br, 320.0)),
        )
}
