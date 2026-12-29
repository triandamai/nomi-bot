use gpui::{
    div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Stateful, Window,
};
use gpui_component::input::Input;
use gpui_component::{Icon, IconName, Sizable};

use super::organization::{button, one_line};
use crate::ds::blocks::{nv_agent_shape, nv_mascot};
use crate::ds::primitives::{nv_choice_chip, NvButtonVariant};
use crate::ds::shapes::resolve_agent_look;
use crate::ds::shells::nv_scroll_y;
use crate::ds::tokens::{CrewId, NomiTokens, R_MD, R_PILL, TEXT_CONTROL, TEXT_META, TEXT_TITLE};
use crate::organization::ago;
use crate::threads::{ThreadPlace, ThreadRow};
use crate::NomiBotApp;

impl NomiBotApp {
    fn open_thread(&mut self, place: &ThreadPlace, window: &mut Window, cx: &mut Context<Self>) {
        self.state.open_thread(place);
        let input = match place {
            ThreadPlace::Project { .. } => &self.project_input,
            _ => &self.composer,
        };
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn start_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.start_thread();
        self.thread_search_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.composer
            .update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// The list beside the open conversation.
    pub fn render_threads(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let threads = &self.state.threads;
        let title = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(TEXT_TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child("Threads"),
            )
            .child(
                button("thread-new", "New thread", NvButtonVariant::Secondary, None, &t)
                    .debug_selector(|| "new-thread".into())
                    .on_click(cx.listener(|this, _, window, cx| this.start_thread(window, cx))),
            );
        let search = div()
            .rounded(px(R_PILL))
            .bg(t.bg)
            .border_1()
            .border_color(t.border)
            .px(px(8.0))
            .child(
                Input::new(&self.thread_search_input)
                    .appearance(false)
                    .cleanable(true)
                    .xsmall()
                    .prefix(
                        Icon::new(IconName::Search)
                            .size(px(13.0))
                            .text_color(t.text_3),
                    ),
            );
        let mut filter = div().flex().gap(px(6.0));
        for (label, waiting) in [("All", false), ("Waiting for you", true)] {
            let id = format!("threads-{label}");
            filter = filter.child(
                nv_choice_chip(id, label, None, threads.waiting_only == waiting, &t).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.state.threads.waiting_only = waiting;
                        cx.notify();
                    }),
                ),
            );
        }

        let mut list = div().w_full().flex().flex_col().gap(px(2.0)).pb(px(12.0));
        let shown = self.state.shown_threads();
        let note = if let Some(error) = &threads.error {
            Some(error.clone())
        } else if !shown.is_empty() {
            None
        } else if threads.waiting_only {
            Some("Nothing is waiting for you.".into())
        } else if threads.search.trim().is_empty() {
            Some("No threads yet. Write a message to start one.".into())
        } else {
            Some("No threads with these words. Try another word.".into())
        };
        if let Some(note) = note {
            list = list.child(
                div()
                    .px(px(8.0))
                    .py(px(10.0))
                    .text_size(px(TEXT_META))
                    .text_color(t.text_2)
                    .child(note),
            );
        }
        for (index, row) in shown.into_iter().enumerate() {
            list = list.child(self.thread_row(index, row, &t, cx));
        }

        div()
            .debug_selector(|| "threads".into())
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(4.0))
                    .pb(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(title)
                    .child(search)
                    .child(filter),
            )
            .child(nv_scroll_y("threads-scroll", &self.threads_scroll, list))
            .into_any_element()
    }

    fn thread_row(
        &self,
        index: usize,
        row: ThreadRow,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let face = match &row.place {
            ThreadPlace::Room { .. } => nv_mascot(CrewId::Nomi, 28.0).into_any_element(),
            ThreadPlace::Chat { agent_id, .. } => {
                let mut crew = self.state.overview.iter().flat_map(|o| &o.agents);
                let seed = crew
                    .find(|a| &a.agent.id == agent_id)
                    .map_or("", |a| a.agent.avatar_seed.as_str());
                let (shape, tone) = resolve_agent_look(agent_id, seed);
                nv_agent_shape(shape, tone, 28.0, true).into_any_element()
            }
            ThreadPlace::Project { .. } => div()
                .size(px(28.0))
                .rounded(px(R_MD))
                .bg(t.surface_2)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::new(IconName::Folder)
                        .size(px(14.0))
                        .text_color(t.text_2),
                )
                .into_any_element(),
        };
        let open = self.state.is_open_thread(&row.place);
        let place = row.place;
        div()
            .id(SharedString::from(format!("thread-{index}")))
            .debug_selector(|| "thread-row".into())
            .w_full()
            .flex_shrink_0()
            .p(px(8.0))
            .rounded(px(R_MD))
            .when(open, |d| d.bg(t.surface_2))
            .hover(|style| style.bg(t.surface_hover))
            .cursor_pointer()
            .flex()
            .gap(px(10.0))
            .on_click(cx.listener(move |this, _, window, cx| this.open_thread(&place, window, cx)))
            .child(div().flex_shrink_0().child(face))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                one_line(row.title, TEXT_CONTROL)
                                    .flex_1()
                                    .min_w_0()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(TEXT_META))
                                    .text_color(t.text_3)
                                    .child(ago(row.updated_at_ms)),
                            ),
                    )
                    .child(
                        one_line(row.last, TEXT_META)
                            .text_color(if row.waiting { t.accent_text } else { t.text_2 }),
                    ),
            )
    }
}
