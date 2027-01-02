use gpui::{
    div, prelude::*, px, relative, Context, Div, FontWeight, SharedString, Stateful,
};
use gpui_component::input::Input;
use gpui_component::{Icon, IconName, Sizable};

use super::organization::{actions, button, one_line, section};
use crate::ds::blocks::{nv_state_banner, NvStateKind};
use crate::ds::primitives::{nv_card, NvButtonVariant, NvCardElevation, NvCardPadding};
use crate::ds::shells::{nv_scroll_y, nv_top_bar};
use crate::ds::tokens::{NomiTokens, R_PILL, TEXT_CONTROL, TEXT_META, TEXT_TITLE};
use crate::library::{Member, MemberDetails};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_library(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let top_bar = nv_top_bar(
            div()
                .text_size(px(TEXT_TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child("Library")
                .into_any_element(),
            button(
                "library-new",
                "New crew member",
                NvButtonVariant::Secondary,
                Some(IconName::Plus),
                &t,
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_new_crew(window, cx)))
            .into_any_element(),
            true,
            &t,
        );
        let search = div()
            .w_full()
            .max_w(px(360.0))
            .rounded(px(R_PILL))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .px(px(8.0))
            .child(
                Input::new(&self.library_search_input)
                    .appearance(false)
                    .cleanable(true)
                    .small()
                    .prefix(
                        Icon::new(IconName::Search)
                            .size(px(13.0))
                            .text_color(t.text_3),
                    ),
            );

        let body = match self.state.library_member() {
            None => div().child(nv_state_banner(
                NvStateKind::Empty,
                "Nobody by that name",
                Some("Try another name or role, or make a new crew member.".into()),
                None,
                &t,
            )),
            Some(open) => {
                let mut members = div().w_full().pb(px(24.0)).flex().flex_wrap().gap(px(12.0));
                for member in self.state.library_members() {
                    let on = member.id == open.member.id;
                    let id = member.id.clone();
                    members = members.child(self.member_tile(member, on, &t).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.state.library.selected = Some(id.clone());
                            cx.notify();
                        }),
                    ));
                }
                // Each side scrolls by itself, so whoever is chosen stays in view.
                let side = |content: Div| div().h_full().flex().flex_col().child(content);
                div()
                    .flex()
                    .gap(px(20.0))
                    .child(
                        side(nv_scroll_y("library-scroll", &self.library_scroll, members))
                            .flex_1()
                            .min_w_0(),
                    )
                    .child(
                        side(nv_scroll_y(
                            "member-scroll",
                            &self.member_scroll,
                            div().w_full().pb(px(24.0)).child(self.member_card(open, &t, cx)),
                        ))
                        .w(px(340.0))
                        .flex_shrink_0(),
                    )
            }
        };

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(top_bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .max_w(px(1080.0))
                    .mx_auto()
                    .px(px(28.0))
                    .pt(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child(search.flex_shrink_0())
                    .child(body.flex_1().min_h_0()),
            )
    }

    fn member_tile(&self, member: Member, open: bool, t: &NomiTokens) -> Stateful<Div> {
        nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
            .id(SharedString::from(format!("member-{}", member.id)))
            .w(px(208.0))
            .flex_shrink_0()
            .when(open, |d| d.border_color(t.accent))
            .hover(|s| s.bg(t.surface_hover))
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(div().child(self.crew_face(&member.id, 40.0)))
            .child(
                div()
                    .w_full()
                    .child(
                        one_line(member.name, TEXT_CONTROL)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text),
                    )
                    .child(one_line(member.role, TEXT_META).text_color(t.text_2)),
            )
    }

    fn member_card(&self, open: MemberDetails, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let text = |text: String| {
            div()
                .text_size(px(TEXT_CONTROL))
                .line_height(relative(1.5))
                .text_color(t.text)
                .child(text)
        };
        nv_card(NvCardElevation::Flat, NvCardPadding::Md, t)
            .debug_selector(|| "member-card".into())
            .w(px(340.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .child(div().flex_shrink_0().child(self.crew_face(&open.member.id, 56.0)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(TEXT_TITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(open.member.name),
                            )
                            .child(
                                div()
                                    .text_size(px(TEXT_META))
                                    .text_color(t.text_2)
                                    .child(open.member.role),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(section("How they work", t))
                    .child(text(open.instructions)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(section("Runs on", t))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(text(open.runs_on).flex_1().min_w_0())
                            .child(
                                button(
                                    "member-model",
                                    "Change",
                                    NvButtonVariant::Secondary,
                                    None,
                                    t,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.state.choose_member_model() {
                                        let provider = this.state.model_picker_provider;
                                        this.fetch_models_for_provider(provider, false, cx);
                                    }
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            .child(
                actions().child(
                    button(
                        "member-thread",
                        "Start a thread",
                        NvButtonVariant::Primary,
                        None,
                        t,
                    )
                    .debug_selector(|| "start-member-thread".into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.start_member_thread();
                        cx.notify();
                    })),
                ),
            )
    }
}
