use gpui::{div, prelude::*, px, Div, FontWeight, SharedString, Stateful};

use crate::ds::blocks::mascot::{nv_agent_shape, nv_mascot, nv_mascot_cluster};
use crate::ds::shapes::{crew_look, AgentShapeName, AgentTone};
use crate::ds::tokens::{CrewId, NomiTokens, R_PILL, TEXT_CONTROL, TEXT_META};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrewRowStatus {
    None,
    NeedsYou,
    Working,
    Unread(u32),
}

#[allow(clippy::too_many_arguments)]
pub fn nv_crew_row(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    role_tag: Option<&'static str>,
    preview: impl Into<SharedString>,
    updated: impl Into<SharedString>,
    crew: CrewId,
    cluster_members: Option<&[CrewId]>,
    status: CrewRowStatus,
    active: bool,
    t: &NomiTokens,
) -> Stateful<Div> {
    let look = crew_look(crew);
    nv_crew_row_shaped(
        id,
        title,
        role_tag,
        preview,
        updated,
        look.shape,
        look.tone,
        cluster_members,
        status,
        active,
        t,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn nv_crew_row_shaped(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    role_tag: Option<&'static str>,
    preview: impl Into<SharedString>,
    updated: impl Into<SharedString>,
    shape: AgentShapeName,
    tone: AgentTone,
    cluster_members: Option<&[CrewId]>,
    status: CrewRowStatus,
    active: bool,
    t: &NomiTokens,
) -> Stateful<Div> {
    let _ = nv_mascot;
    let avatar = if let Some(members) = cluster_members {
        nv_mascot_cluster(members)
    } else {
        div()
            .w(px(34.0))
            .h(px(34.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(nv_agent_shape(shape, tone, 30.0, true))
    };

    let avatar_with_badge = div()
        .relative()
        .w(px(36.0))
        .h(px(36.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(avatar)
        .map(|el| match status {
            CrewRowStatus::None => el,
            CrewRowStatus::NeedsYou => el.child(
                div()
                    .absolute()
                    .right(px(-2.0))
                    .bottom(px(-2.0))
                    .w(px(16.0))
                    .h(px(16.0))
                    .rounded(px(R_PILL))
                    .bg(t.warn_badge_bg)
                    .border_2()
                    .border_color(t.rail)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.warn_badge_ink)
                            .child("?"),
                    ),
            ),
            CrewRowStatus::Working => el.child(
                div()
                    .absolute()
                    .right(px(0.0))
                    .bottom(px(0.0))
                    .w(px(11.0))
                    .h(px(11.0))
                    .rounded(px(R_PILL))
                    .bg(t.accent)
                    .border_2()
                    .border_color(t.rail),
            ),
            CrewRowStatus::Unread(n) => el.child(
                div()
                    .absolute()
                    .right(px(-2.0))
                    .bottom(px(-2.0))
                    .min_w(px(16.0))
                    .h(px(16.0))
                    .px(px(4.0))
                    .rounded(px(R_PILL))
                    .bg(t.accent)
                    .border_2()
                    .border_color(t.rail)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.accent_ink)
                            .child(n.to_string()),
                    ),
            ),
        });

    let preview_str = preview.into();

    div()
        .id(id.into())
        .w_full()
        .px(px(9.0))
        .py(px(8.0))
        .rounded(px(11.0))
        .border_1()
        .border_color(if active {
            t.border
        } else {
            gpui::rgba(0x00000000).into()
        })
        .bg(if active {
            t.surface
        } else {
            gpui::rgba(0x00000000).into()
        })
        .cursor_pointer()
        .when(!active, |d| d.hover(|s| s.bg(t.surface_hover)))
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(avatar_with_badge)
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
                        .justify_between()
                        .gap(px(6.0))
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(TEXT_CONTROL))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .truncate()
                                        .child(title.into()),
                                )
                                .when_some(role_tag, |d, tag| {
                                    d.child(
                                        div()
                                            .flex_shrink_0()
                                            .px(px(5.0))
                                            .py(px(1.0))
                                            .rounded(px(5.0))
                                            .bg(t.surface_2)
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(t.text_3)
                                            .child(tag),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(10.5))
                                .text_color(t.text_3)
                                .child(updated.into()),
                        ),
                )
                .when(!preview_str.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(TEXT_META))
                            .text_color(t.text_3)
                            .truncate()
                            .child(preview_str),
                    )
                }),
        )
}
