use gpui::{
    div, prelude::*, px, AnyElement, Context, FontWeight, IntoElement, SharedString, Window,
};
use gpui_component::input::Input;
use gpui_component::scroll::ScrollableElement;
use gpui_component::{Icon, IconName, Sizable, TitleBar};

use crate::ds::blocks::{
    nv_crew_row, nv_crew_row_shaped, nv_file_chip, nv_mascot, nv_plan_card, CrewRowStatus,
};
use crate::ds::shapes::resolve_agent_look;
use crate::ds::primitives::segmented::{nv_segmented_option, nv_segmented_track};
use crate::ds::primitives::{nv_badge, nv_button, NvBadgeTone, NvButtonSize, NvButtonVariant};
use crate::ds::tokens::{
    apply_nomi_theme, phase_label, runtime_label, CrewId, NomiTokens, R_PILL, R_SM, TEXT_META,
};
use crate::state::{
    CrewFilter, NavPage, RailTab, StudioFilter, StudioProjectKind, WorkspaceHubTab,
};
use nomibot_core::{AgentPhase, AgentProfile, Command, StopScope};
use nomibot_engine::base_name;
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_titlebar(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let page_title = match self.state.active_page {
            NavPage::Home => "Home".to_owned(),
            NavPage::NewCrew => "New crew member".to_owned(),
            NavPage::ShowcaseSession => "All Components Session".to_owned(),
            NavPage::Chats => self
                .state
                .selected_agent()
                .map(|a| a.agent.name.clone())
                .unwrap_or_else(|| "Crew".into()),
            NavPage::Channels => self
                .state
                .overview
                .as_ref()
                .and_then(|o| {
                    o.channels
                        .iter()
                        .find(|c| Some(&c.id) == self.state.selected_channel_id.as_ref())
                })
                .map(|c| format!("# {}", c.name))
                .unwrap_or_else(|| "Rooms".into()),
            NavPage::WorkspaceHub => "Settings".into(),
            NavPage::Scout => "Scout".into(),
            NavPage::Workflows => "Workflows".into(),
            NavPage::Plugins => "Plugins Studio".into(),
            NavPage::Host => "Remote Host".into(),
            NavPage::DesignSystem => "Design System".into(),
            NavPage::Organization => "Organization".into(),
        };

        TitleBar::new().bg(t.rail).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .justify_between()
                .pr(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text)
                                .child("NomiBot"),
                        )
                        .child(div().text_size(px(TEXT_META)).text_color(t.text_3).child("·"))
                        .child(
                            div()
                                .text_size(px(TEXT_META))
                                .text_color(t.text_2)
                                .truncate()
                                .child(page_title),
                        ),
                )
                .child(
                    div()
                        .id("tb-host")
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(R_PILL))
                        .bg(t.surface)
                        .border_1()
                        .border_color(t.border)
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.open_workspace_hub(WorkspaceHubTab::Host);
                            cx.notify();
                        }))
                        .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(t.accent))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(t.text_2)
                                .child(self.state.gateway_addr.clone()),
                        ),
                ),
        )
    }

    pub fn render_spine(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let needs_count = self.state.needs_you_count();

        let spine_btn = |id: &'static str, icon: IconName, active: bool, badge: Option<u32>| {
            div()
                .id(id)
                .relative()
                .w(px(36.0))
                .h(px(36.0))
                .rounded(px(R_SM))
                .bg(if active {
                    t.surface_2
                } else {
                    gpui::rgba(0x00000000).into()
                })
                .border_1()
                .border_color(if active {
                    t.border
                } else {
                    gpui::rgba(0x00000000).into()
                })
                .hover(|s| s.bg(t.surface_hover))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::new(icon)
                        .size(px(17.0))
                        .text_color(if active { t.text } else { t.text_3 }),
                )
                .when_some(badge.filter(|n| *n > 0), |d, n| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(2.0))
                            .right(px(2.0))
                            .min_w(px(15.0))
                            .h(px(15.0))
                            .px(px(3.0))
                            .rounded(px(R_PILL))
                            .bg(t.accent)
                            .border_2()
                            .border_color(t.rail)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.accent_ink)
                                    .child(n.to_string()),
                            ),
                    )
                })
        };

        let top = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .id("spine-brand")
                    .w(px(36.0))
                    .h(px(36.0))
                    .rounded(px(10.0))
                    .hover(|s| s.bg(t.surface_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.open_home();
                        cx.notify();
                    }))
                    .child(nv_mascot(CrewId::Nomi, 26.0)),
            )
            .child(
                spine_btn("sp-home", IconName::LayoutDashboard, self.state.active_page == NavPage::Home, None)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.open_home();
                        cx.notify();
                    })),
            )
            .child(
                spine_btn("sp-chats", IconName::Inbox, self.state.active_page == NavPage::Chats, None)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.active_page = NavPage::Chats;
                        this.state.rail_tab = RailTab::Crew;
                        this.state.refresh_all();
                        cx.notify();
                    })),
            )
            .child(
                spine_btn("sp-rooms", IconName::Globe, self.state.active_page == NavPage::Channels, None)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.active_page = NavPage::Channels;
                        this.state.refresh_all();
                        cx.notify();
                    })),
            )
            .child(
                spine_btn(
                    "sp-organization",
                    IconName::Building2,
                    self.state.active_page == NavPage::Organization,
                    None,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let tab = this.state.organization.tab;
                    this.state.open_organization(tab);
                    cx.notify();
                })),
            );

        let bottom = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .child(
                spine_btn("sp-search", IconName::Search, self.state.command_palette_open, None)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_command_palette(window, cx);
                    })),
            )
            .child(
                spine_btn(
                    "sp-rail",
                    if self.state.rail_open {
                        IconName::PanelLeftClose
                    } else {
                        IconName::PanelLeftOpen
                    },
                    false,
                    None,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.rail_open = !this.state.rail_open;
                    cx.notify();
                })),
            )
            .child(
                spine_btn(
                    "sp-theme",
                    if self.state.dark_mode {
                        IconName::Sun
                    } else {
                        IconName::Moon
                    },
                    false,
                    None,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.state.dark_mode = !this.state.dark_mode;
                    apply_nomi_theme(this.state.dark_mode, Some(window), cx);
                    cx.notify();
                })),
            )
            .child(
                div()
                    .id("sp-user")
                    .relative()
                    .mt(px(4.0))
                    .w(px(30.0))
                    .h(px(30.0))
                    .rounded(px(R_PILL))
                    .bg(if self.state.active_page == NavPage::WorkspaceHub {
                        t.accent_soft
                    } else {
                        t.surface_2
                    })
                    .border_1()
                    .border_color(if self.state.active_page == NavPage::WorkspaceHub {
                        t.accent
                    } else {
                        t.border_strong
                    })
                    .hover(|s| s.bg(t.surface_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.open_workspace_hub(WorkspaceHubTab::Account);
                        cx.notify();
                    }))
                    .when(needs_count > 0, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(-2.0))
                                .right(px(-2.0))
                                .w(px(9.0))
                                .h(px(9.0))
                                .rounded(px(R_PILL))
                                .bg(t.accent)
                                .border_2()
                                .border_color(t.rail),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_2)
                            .child(
                                self.state
                                    .profile
                                    .profile
                                    .as_ref()
                                    .map(|p| p.initials())
                                    .unwrap_or_default(),
                            ),
                    ),
            );

        div()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .child(top)
            .child(bottom)
            .into_any_element()
    }

    pub fn render_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let agents = self.state.filtered_agents();
        let channels = self.state.filtered_channels();
        let unread_total = self.state.needs_you_count();

        let top_seg = nv_segmented_track(&t)
            .child(
                nv_segmented_option(
                    "rail-tab-crew",
                    "Crew",
                    Some(IconName::Bot),
                    self.state.rail_tab == RailTab::Crew,
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.rail_tab = RailTab::Crew;
                    cx.notify();
                })),
            )
            .child(
                nv_segmented_option(
                    "rail-tab-studio",
                    "Studio",
                    Some(IconName::Settings2),
                    self.state.rail_tab == RailTab::Studio,
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.rail_tab = RailTab::Studio;
                    cx.notify();
                })),
            );

        let search_row = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .rounded(px(R_PILL))
                    .bg(t.bg)
                    .border_1()
                    .border_color(t.border)
                    .px(px(8.0))
                    .child(
                        Input::new(&self.sidebar_search_input)
                            .appearance(false)
                            .cleanable(true)
                            .xsmall()
                            .prefix(
                                Icon::new(IconName::Search)
                                    .size(px(13.0))
                                    .text_color(t.text_3),
                            ),
                    ),
            )
            .child(
                div()
                    .id("rail-add-crew")
                    .w(px(30.0))
                    .h(px(30.0))
                    .flex_shrink_0()
                    .rounded(px(R_PILL))
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.border)
                    .hover(|s| s.bg(t.surface_hover).border_color(t.border_strong))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_new_crew(window, cx);
                    }))
                    .child(Icon::new(IconName::Plus).size(px(14.0)).text_color(t.text_2)),
            );

        let filter_tabs = div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .px(px(4.0))
            .border_b_1()
            .border_color(t.border)
            .child(
                div()
                    .id("rf-all")
                    .pb(px(7.0))
                    .border_b_2()
                    .border_color(if self.state.crew_filter == CrewFilter::All {
                        t.text
                    } else {
                        gpui::rgba(0x00000000).into()
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.crew_filter = CrewFilter::All;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(TEXT_META))
                            .font_weight(if self.state.crew_filter == CrewFilter::All {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if self.state.crew_filter == CrewFilter::All {
                                t.text
                            } else {
                                t.text_3
                            })
                            .child("All"),
                    ),
            )
            .child(
                div()
                    .id("rf-unread")
                    .pb(px(7.0))
                    .border_b_2()
                    .border_color(if self.state.crew_filter == CrewFilter::Unread {
                        t.text
                    } else {
                        gpui::rgba(0x00000000).into()
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.crew_filter = CrewFilter::Unread;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(TEXT_META))
                            .font_weight(if self.state.crew_filter == CrewFilter::Unread {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if self.state.crew_filter == CrewFilter::Unread {
                                t.text
                            } else {
                                t.text_3
                            })
                            .child("Needs you"),
                    )
                    .when(unread_total > 0, |d| {
                        d.child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(R_PILL))
                                .bg(t.surface_2)
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.text_2)
                                .child(unread_total.to_string()),
                        )
                    }),
            );

        let mut list_content = div().flex().flex_col().gap(px(4.0)).py(px(8.0));

        if self.state.rail_tab == RailTab::Crew {
            let needs_agents: Vec<_> = agents
                .iter()
                .filter(|a| {
                    a.pending_approvals > 0
                        || matches!(
                            a.phase,
                            nomibot_core::AgentPhase::WaitingApproval
                                | nomibot_core::AgentPhase::WaitingAnswer
                        )
                })
                .cloned()
                .collect();

            if !needs_agents.is_empty() {
                list_content = list_content.child(
                    div()
                        .px(px(6.0))
                        .pt(px(2.0))
                        .pb(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_3)
                                .child("Needs you"),
                        )
                        .child(nv_badge(
                            needs_agents.len().to_string(),
                            NvBadgeTone::Warn,
                            false,
                            &t,
                        )),
                );
                for a in needs_agents {
                    let aid = a.agent.id.clone();
                    let (shape, tone) = resolve_agent_look(&a.agent.id, &a.agent.avatar_seed);
                    let active = self.state.active_page == NavPage::Chats
                        && self.state.selected_agent_id == aid;
                    list_content = list_content.child(
                        nv_crew_row_shaped(
                            SharedString::from(format!("need-{aid}")),
                            a.agent.name.clone(),
                            Some(role_tag(&a.agent)),
                            a.agent.title.clone(),
                            "Now",
                            shape,
                            tone,
                            None,
                            CrewRowStatus::NeedsYou,
                            active,
                            &t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.selected_agent_id = aid.clone();
                            this.state.selected_thread_id = None;
                            this.state.active_page = NavPage::Chats;
                            this.state.reset_chat_pagination();
                            this.state.refresh_all();
                            cx.notify();
                        })),
                    );
                }
            }

            if !channels.is_empty() && self.state.crew_filter == CrewFilter::All {
                list_content = list_content.child(
                    div()
                        .px(px(6.0))
                        .pt(px(8.0))
                        .pb(px(4.0))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text_3)
                        .child("Project rooms"),
                );
                for ch in channels {
                    let cid = ch.id.clone();
                    let active = self.state.active_page == NavPage::Channels
                        && self.state.selected_channel_id.as_deref() == Some(cid.as_str());
                    let member = |id: &String| {
                        let everyone = self.state.overview.iter().flat_map(|o| &o.agents);
                        everyone.map(|a| &a.agent).find(|a| &a.id == id)
                    };
                    let members: Vec<CrewId> = ch
                        .member_agent_ids
                        .iter()
                        .filter_map(member)
                        .map(|a| CrewId::from_agent(&a.id, &a.avatar_seed))
                        .take(4)
                        .collect();
                    let lead = ch.owner_agent_id.as_ref().and_then(member);
                    list_content = list_content.child(
                        nv_crew_row(
                            SharedString::from(format!("ch-{cid}")),
                            ch.name.clone(),
                            Some("Crew room"),
                            format!(
                                "Led by {}",
                                lead.map_or("Nomi", |a| a.name.as_str())
                            ),
                            "",
                            CrewId::Nomi,
                            Some(&members),
                            CrewRowStatus::None,
                            active,
                            &t,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.selected_channel_id = Some(cid.clone());
                            this.state.active_page = NavPage::Channels;
                            this.state.reset_chat_pagination();
                            this.state.refresh_all();
                            cx.notify();
                        })),
                    );
                }
            }

            list_content = list_content.child(
                div()
                    .px(px(6.0))
                    .pt(px(10.0))
                    .pb(px(4.0))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text_3)
                    .child("Direct crew"),
            );

            for a in agents {
                let aid = a.agent.id.clone();
                let (shape, tone) = resolve_agent_look(&a.agent.id, &a.agent.avatar_seed);
                let active = self.state.active_page == NavPage::Chats
                    && self.state.selected_agent_id == aid;
                let rt = runtime_label(a.agent.runtime_kind, a.agent.acp_flavor);
                let status = if a.pending_approvals > 0
                    || matches!(
                        a.phase,
                        nomibot_core::AgentPhase::WaitingApproval
                            | nomibot_core::AgentPhase::WaitingAnswer
                    ) {
                    CrewRowStatus::NeedsYou
                } else if matches!(
                    a.phase,
                    nomibot_core::AgentPhase::Thinking
                        | nomibot_core::AgentPhase::CallingTool
                        | nomibot_core::AgentPhase::WritingReply
                ) {
                    CrewRowStatus::Working
                } else if a.queued_count > 0 {
                    CrewRowStatus::Unread(a.queued_count)
                } else {
                    CrewRowStatus::None
                };

                list_content = list_content.child(
                    nv_crew_row_shaped(
                        SharedString::from(format!("crew-{aid}")),
                        a.agent.name.clone(),
                        Some(role_tag(&a.agent)),
                        format!("{rt} · {}", a.agent.model_id),
                        phase_label(a.phase),
                        shape,
                        tone,
                        None,
                        status,
                        active,
                        &t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.selected_agent_id = aid.clone();
                        this.state.selected_thread_id = None;
                        this.state.active_page = NavPage::Chats;
                        this.state.reset_chat_pagination();
                        this.state.refresh_all();
                        cx.notify();
                    })),
                );
            }
        } else {
            let studio_filters = [
                (StudioFilter::All, "All"),
                (StudioFilter::Video, "Video"),
                (StudioFilter::Presentation, "Deck"),
                (StudioFilter::Code, "Code"),
            ];
            let mut filter_row = div().flex().items_center().gap(px(4.0)).pb(px(4.0));
            for (flt, label) in studio_filters {
                let active = self.state.studio_filter == flt;
                filter_row = filter_row.child(
                    div()
                        .id(SharedString::from(format!("studio-flt-{label}")))
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(R_SM))
                        .bg(if active {
                            t.surface_2
                        } else {
                            gpui::rgba(0x00000000).into()
                        })
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.studio_filter = flt;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(if active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if active { t.text } else { t.text_3 })
                                .child(label),
                        ),
                );
            }
            list_content = list_content.child(filter_row);

            let new_row = div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .pb(px(6.0))
                .child(
                    nv_button(
                        "studio-new-video",
                        "Video",
                        NvButtonVariant::Secondary,
                        NvButtonSize::Sm,
                        Some(IconName::Plus),
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state
                            .create_studio_project(StudioProjectKind::Video, "");
                        cx.notify();
                    })),
                )
                .child(
                    nv_button(
                        "studio-new-deck",
                        "Deck",
                        NvButtonVariant::Secondary,
                        NvButtonSize::Sm,
                        Some(IconName::Plus),
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state
                            .create_studio_project(StudioProjectKind::Presentation, "");
                        cx.notify();
                    })),
                )
                .child(
                    nv_button(
                        "studio-new-code",
                        "Code",
                        NvButtonVariant::Secondary,
                        NvButtonSize::Sm,
                        Some(IconName::Plus),
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state
                            .create_studio_project(StudioProjectKind::Code, "");
                        cx.notify();
                    })),
                );
            list_content = list_content.child(new_row);

            if self.state.studio_projects.is_empty() {
                list_content = list_content.child(
                    div()
                        .px(px(6.0))
                        .py(px(8.0))
                        .text_size(px(TEXT_META))
                        .text_color(t.text_3)
                        .child("Nothing here yet. Choose Video, Deck, or Code to start."),
                );
            }
            for proj in self.state.filtered_studio_projects() {
                let pid = proj.id.clone();
                let active = self.state.active_page == NavPage::Chats
                    && self.state.selected_studio_project_id.as_deref() == Some(pid.as_str());
                let (icon, badge_tone) = match proj.kind {
                    StudioProjectKind::Video => (IconName::GalleryVerticalEnd, NvBadgeTone::Violet),
                    StudioProjectKind::Presentation => (IconName::LayoutDashboard, NvBadgeTone::Warn),
                    StudioProjectKind::Code => (IconName::SquareTerminal, NvBadgeTone::Accent),
                };
                list_content = list_content.child(
                    div()
                        .id(SharedString::from(format!("studio-proj-{pid}")))
                        .px(px(10.0))
                        .py(px(9.0))
                        .rounded(px(10.0))
                        .bg(if active {
                            t.surface
                        } else {
                            gpui::rgba(0x00000000).into()
                        })
                        .border_1()
                        .border_color(if active {
                            t.border
                        } else {
                            gpui::rgba(0x00000000).into()
                        })
                        .hover(|s| s.bg(t.surface_hover))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state.open_studio_project(&pid);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w(px(30.0))
                                .h(px(30.0))
                                .rounded(px(8.0))
                                .bg(t.surface_2)
                                .border_1()
                                .border_color(t.border)
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    Icon::new(icon)
                                        .size(px(15.0))
                                        .text_color(if active { t.accent_text } else { t.text_2 }),
                                ),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .min_w_0()
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(t.text)
                                                .truncate()
                                                .child(proj.title),
                                        )
                                        .child(nv_badge(
                                            proj.kind.label(),
                                            badge_tone,
                                            false,
                                            &t,
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.text_3)
                                        .truncate()
                                        .child(proj.subtitle),
                                ),
                        ),
                );
            }
        }

        let agent_count = self
            .state
            .overview
            .as_ref()
            .map(|o| o.agents.len())
            .unwrap_or(0);
        let working_count = self
            .state
            .overview
            .iter()
            .flat_map(|o| &o.agents)
            .filter(|a| {
                !matches!(
                    a.phase,
                    AgentPhase::Idle
                        | AgentPhase::Stopped
                        | AgentPhase::Failed
                        | AgentPhase::WaitingApproval
                        | AgentPhase::WaitingAnswer
                )
            })
            .count();
        let paired_count = self
            .state
            .host_status
            .as_ref()
            .map(|h| h.paired_devices.iter().filter(|d| !d.revoked).count())
            .unwrap_or(0);

        div()
            .h_full()
            .px(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(top_seg)
            .child(search_row)
            .when(self.state.rail_tab == RailTab::Crew, |d| d.child(filter_tabs))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(list_content),
            )
            .child(
                nv_plan_card(
                    "rail-host-card",
                    "Local Host",
                    "Manage",
                    working_count as f32 / agent_count.max(1) as f32,
                    format!("{working_count} of {agent_count} crew working"),
                    format!("{paired_count} mobile"),
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.open_workspace_hub(WorkspaceHubTab::Host);
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    pub fn render_composer_toolbars(
        &self,
        cta_label: &'static str,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement) {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let model_label = self
            .state
            .selected_agent()
            .map(|a| a.agent.model_id.clone())
            .unwrap_or_else(|| "Select model".into());
        let is_busy = matches!(self.state.active_page, NavPage::Chats | NavPage::Channels)
            && self
                .state
                .selected_agent()
                .is_some_and(|a| a.phase != AgentPhase::Idle);

        let left = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .min_w_0()
            .child(
                nv_button(
                    "cmp-attach",
                    "Attach",
                    NvButtonVariant::Secondary,
                    NvButtonSize::Sm,
                    Some(IconName::Plus),
                    None,
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pick_composer_attachments(cx);
                })),
            )
            .child(
                div()
                    .id("cmp-model")
                    .px(px(9.0))
                    .h(px(26.0))
                    .rounded(px(R_SM))
                    .bg(t.surface_2)
                    .border_1()
                    .border_color(t.border)
                    .hover(|s| s.bg(t.surface_hover).border_color(t.border_strong))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_model_picker_dialog(cx);
                    }))
                    .child(
                        Icon::new(IconName::Settings)
                            .size(px(12.0))
                            .text_color(t.accent_text),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.text)
                            .truncate()
                            .child(model_label),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(px(11.5))
                            .text_color(t.text_3),
                    ),
            )
            .into_any_element();

        let right = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_shrink_0()
            .child(if is_busy {
                nv_button(
                    "cmp-stop",
                    "Stop",
                    NvButtonVariant::Danger,
                    NvButtonSize::Sm,
                    Some(IconName::Close),
                    None,
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let _ = this.state.dispatch(Command::StopAgent {
                        scope: StopScope::Agent {
                            agent_id: this.state.selected_agent_id.clone(),
                        },
                    });
                    cx.notify();
                }))
                .into_any_element()
            } else {
                nv_button(
                    "cmp-send",
                    cta_label,
                    NvButtonVariant::Primary,
                    NvButtonSize::Sm,
                    None,
                    Some(IconName::ArrowUp),
                    &t,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.submit_composer(window, cx);
                }))
                .into_any_element()
            })
            .into_any_element();

        (left, right)
    }

    pub fn render_attachments_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.state.composer_attachments.is_empty() {
            return None;
        }
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let mut row = div().flex().flex_wrap().gap(px(6.0)).pb(px(4.0));
        for att in &self.state.composer_attachments {
            let aid = att.id.clone();
            row = row.child(nv_file_chip(
                att.name.clone(),
                att.detail.clone(),
                att.status,
                None,
                nv_button(
                    SharedString::from(format!("att-rm-{aid}")),
                    "",
                    NvButtonVariant::Ghost,
                    NvButtonSize::Sm,
                    Some(IconName::Close),
                    None,
                    &t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.remove_attachment(&aid);
                    cx.notify();
                }))
                .into_any_element(),
                &t,
            ));
        }
        Some(row.into_any_element())
    }
}

/// What someone does: the specialist they were built on, or their starter role.
pub fn role_tag(agent: &AgentProfile) -> &'static str {
    agent
        .base_soul_id
        .as_deref()
        .and_then(base_name)
        .unwrap_or_else(|| CrewId::from_agent(&agent.id, &agent.avatar_seed).role_hint())
}
