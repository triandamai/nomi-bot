use gpui::{div, prelude::*, px, Context, Div, FontWeight, SharedString, Stateful};
use gpui_component::{Icon, IconName};

use super::organization::{actions, button, list_card, section};
use crate::ds::primitives::{nv_badge, nv_choice_chip, NvBadgeTone, NvButtonVariant};
use crate::ds::tokens::{NomiTokens, R_LG, R_MD, TEXT_CONTROL, TEXT_META};
use crate::projects::{ProjectGroup, ProjectRow};
use crate::workspace::ResultStatus;
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn project_list(&self, t: &NomiTokens, cx: &mut Context<Self>) -> Div {
        let groups = self.state.project_groups();
        let shown = self.state.shown_project_groups();
        let mut page = div().w_full().flex().flex_col().gap(px(16.0));
        if groups.len() > 1 {
            let chosen = (shown.len() == 1).then(|| shown[0].0);
            let mut chips = div().flex().flex_shrink_0().flex_wrap().gap(px(8.0));
            let every = groups.iter().map(|(group, _)| (Some(*group), group.label()));
            for (group, label) in [(None, "All")].into_iter().chain(every) {
                let id = format!("projects-{label}");
                chips = chips.child(
                    nv_choice_chip(id, label, None, chosen == group, t).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.state.organization.project_group = group;
                            cx.notify();
                        },
                    )),
                );
            }
            page = page.child(chips);
        }
        for (group, rows) in shown {
            let mut card = list_card(t).flex_shrink_0();
            let last = rows.len() - 1;
            for (index, row) in rows.into_iter().enumerate() {
                card = card.child(project_row(group, row, (index == 0, index == last), t, cx));
            }
            page = page.child(section(group.label(), t)).child(card);
        }
        page
    }
}

fn project_row(
    group: ProjectGroup,
    row: ProjectRow,
    (first, last): (bool, bool),
    t: &NomiTokens,
    cx: &mut Context<NomiBotApp>,
) -> Stateful<Div> {
    let (icon, color) = match group {
        ProjectGroup::Code => (IconName::SquareTerminal, t.info),
        ProjectGroup::Creative => (IconName::Palette, t.violet),
        ProjectGroup::Other => (IconName::Folder, t.text_3),
    };
    let badge = row.status.map(|status| {
        let (label, tone) = match status {
            ResultStatus::WaitingForYou => ("Waiting for you", NvBadgeTone::Warn),
            ResultStatus::Working => ("Working", NvBadgeTone::Accent),
            ResultStatus::Paused => ("Paused", NvBadgeTone::Danger),
            ResultStatus::Stopped => ("Stopped", NvBadgeTone::Neutral),
            ResultStatus::Done => ("Done", NvBadgeTone::Neutral),
        };
        nv_badge(label, tone, status == ResultStatus::Working, t)
    });
    let id = row.id;
    let button_id = SharedString::from(format!("project-open-{id}"));
    div()
        .id(SharedString::from(format!("project-{id}")))
        .debug_selector(|| "project-row".into())
        .w_full()
        .px(px(16.0))
        .py(px(12.0))
        .when(!last, |d| d.border_b_1().border_color(t.border))
        // The card does not cut off the corners of the hover color.
        .when(first, |d| d.rounded_t(px(R_LG - 1.0)))
        .when(last, |d| d.rounded_b(px(R_LG - 1.0)))
        .flex()
        .items_center()
        .gap(px(14.0))
        .cursor_pointer()
        .hover(|style| style.bg(t.surface_hover))
        // The button is part of the row, so a click on it opens the project too.
        .on_click(cx.listener(move |this, _, window, cx| this.open_project(&id, window, cx)))
        .child(
            div()
                .size(px(36.0))
                .flex_shrink_0()
                .rounded(px(R_MD))
                .bg(t.surface_2)
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icon).size(px(16.0)).text_color(color)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(TEXT_CONTROL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(row.name),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(TEXT_META))
                        .text_color(t.text_2)
                        .child(row.about),
                ),
        )
        .child(
            actions()
                .flex_shrink_0()
                .children(badge)
                .child(button(button_id, "Open", NvButtonVariant::Secondary, None, t)),
        )
}
