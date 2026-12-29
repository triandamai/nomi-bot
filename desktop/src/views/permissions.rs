use gpui::{
    div, linear_color_stop, linear_gradient, point, prelude::*, px, relative, rgb, rgba,
    AnyElement, BoxShadow, Context, FontWeight, IntoElement, SharedString, Window,
};
use gpui_component::{Icon, IconName, TitleBar};

use crate::ds::primitives::{
    nv_badge, nv_button, nv_card, NvBadgeTone, NvButtonSize, NvButtonVariant, NvCardElevation,
    NvCardPadding,
};
use crate::ds::tokens::{NomiTokens, R_LG, R_MD, R_PILL, TEXT_META};
use crate::permissions::ComputerPermissionKind;
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_permissions_screen(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let perms = &self.state.permissions;
        let sr_granted = perms.screen_recording_granted;
        let ax_granted = perms.accessibility_granted;
        let all_granted = perms.all_granted();

        let titlebar = TitleBar::new().bg(rgba(0x00000000)).border_b_0();

        let step_dots = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .child(
                div()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded(px(R_PILL))
                    .bg(t.text_3),
            )
            .child(
                div()
                    .w(px(22.0))
                    .h(px(6.0))
                    .rounded(px(R_PILL))
                    .bg(t.text),
            )
            .child(
                div()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded(px(R_PILL))
                    .bg(t.text_3),
            );

        let hero_card = render_computer_use_hero(&t);

        let section_header = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child("Enable Computer Use"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_3)
                            .child("Let NomiBot see and interact with apps on this computer."),
                    ),
            )
            .child(
                nv_button(
                    "perm-check-again",
                    "Check again",
                    NvButtonVariant::Secondary,
                    NvButtonSize::Sm,
                    Some(IconName::Undo2),
                    None,
                    &t,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.refresh_permissions();
                    if this.state.permissions.all_granted() {
                        this.close_permission_guide(cx);
                        this.state.toast_message =
                            Some("All Computer Use permissions are enabled.".into());
                    } else {
                        this.state.toast_message =
                            Some("Checked macOS Computer Use permissions.".into());
                    }
                    cx.notify();
                })),
            );

        let perm_card = nv_card(NvCardElevation::Flat, NvCardPadding::None, &t)
            .w_full()
            .rounded(px(R_LG))
            .overflow_hidden()
            .child(self.render_permission_row(
                ComputerPermissionKind::ScreenRecording,
                sr_granted,
                &t,
                cx,
            ))
            .child(div().w_full().h(px(1.0)).bg(t.border))
            .child(self.render_permission_row(
                ComputerPermissionKind::Accessibility,
                ax_granted,
                &t,
                cx,
            ));

        let primary_bg = t.text;
        let primary_fg = t.bg;
        let primary_hover = if t.dark {
            rgba(0xFFFFFFDD)
        } else {
            rgba(0x111111DD)
        };

        let cta_stack = div()
            .w(px(248.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .id("perm-open-nomibot")
                    .w_full()
                    .h(px(42.0))
                    .rounded(px(R_PILL))
                    .bg(primary_bg)
                    .text_color(primary_fg)
                    .hover(move |s| s.bg(primary_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_permission_guide(cx);
                        this.state.complete_permissions_onboarding();
                        cx.notify();
                    }))
                    .child(if self.state.agent_setup_completed {
                        "Open NomiBot"
                    } else {
                        "Continue"
                    }),
            )
            .child(
                div()
                    .id("perm-back")
                    .w_full()
                    .h(px(40.0))
                    .rounded(px(R_PILL))
                    .bg(t.surface_2)
                    .border_1()
                    .border_color(t.border)
                    .text_color(t.text)
                    .hover(move |s| s.bg(t.surface_hover))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_permission_guide(cx);
                        if this.state.permissions_reopened_from_app {
                            this.state.permissions_reopened_from_app = false;
                            this.state.permissions.completed = true;
                            cx.notify();
                        } else {
                            this.change_name(window, cx);
                        }
                    }))
                    .child("Back"),
            )
            .child(
                div()
                    .pt(px(2.0))
                    .text_size(px(TEXT_META))
                    .text_color(if all_granted {
                        t.accent_text
                    } else {
                        t.text_3
                    })
                    .child(if all_granted {
                        "Computer Use is ready on this Mac."
                    } else {
                        "You can grant these now or later from Inspector."
                    }),
            );

        let content = div()
            .w_full()
            .max_w(px(476.0))
            .px(px(20.0))
            .py(px(12.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(22.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .child(step_dots)
                    .child(
                        div()
                            .text_size(px(28.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child("NomiBot might control your computer"),
                    ),
            )
            .child(hero_card)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(section_header)
                    .child(perm_card),
            )
            .child(cta_stack);

        div()
            .relative()
            .size_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(titlebar)
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .pb(px(24.0))
                    .child(content),
            )
    }

    fn render_permission_row(
        &self,
        kind: ComputerPermissionKind,
        granted: bool,
        t: &NomiTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let icon_tile = match kind {
            ComputerPermissionKind::ScreenRecording => render_screen_icon_tile(t),
            ComputerPermissionKind::Accessibility => render_accessibility_icon_tile(t),
        };

        let btn_id: SharedString = match kind {
            ComputerPermissionKind::ScreenRecording => "perm-grant-screen".into(),
            ComputerPermissionKind::Accessibility => "perm-grant-accessibility".into(),
        };

        let action: AnyElement = if granted {
            nv_badge("Granted", NvBadgeTone::Accent, true, t).into_any_element()
        } else {
            div()
                .id(btn_id)
                .px(px(16.0))
                .h(px(34.0))
                .rounded(px(R_MD))
                .bg(rgb(0x0A84FF))
                .hover(|s| s.bg(rgb(0x2896FF)))
                .text_color(rgb(0xFFFFFF))
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_permission_guide(kind, cx);
                }))
                .child("Grant")
                .into_any_element()
        };

        div()
            .w_full()
            .px(px(16.0))
            .py(px(14.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(14.0))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(icon_tile)
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(kind.title()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(relative(1.42))
                                    .text_color(t.text_3)
                                    .child(kind.description()),
                            ),
                    ),
            )
            .child(action)
            .into_any_element()
    }
}

fn render_computer_use_hero(t: &NomiTokens) -> AnyElement {
    let backdrop = linear_gradient(
        135.0,
        linear_color_stop(rgb(0xB9DDFF), 0.0),
        linear_color_stop(rgb(0x7FA7FF), 1.0),
    );

    let mini_window = div()
        .w(px(232.0))
        .h(px(132.0))
        .rounded(px(12.0))
        .bg(rgb(0xF6F7FA))
        .border_1()
        .border_color(rgba(0xFFFFFF99))
        .shadow(vec![BoxShadow {
            color: rgba(0x1E3A8A38).into(),
            offset: point(px(0.0), px(10.0)),
            blur_radius: px(22.0),
            spread_radius: px(0.0),
        }])
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .h(px(24.0))
                .px(px(10.0))
                .bg(rgb(0xD8DCE4))
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(div().w(px(8.0)).h(px(8.0)).rounded(px(R_PILL)).bg(rgb(0xFF5F56)))
                .child(div().w(px(8.0)).h(px(8.0)).rounded(px(R_PILL)).bg(rgb(0xFFBD2E)))
                .child(div().w(px(8.0)).h(px(8.0)).rounded(px(R_PILL)).bg(rgb(0x27C93F))),
        )
        .child(
            div()
                .flex_1()
                .w_full()
                .p(px(14.0))
                .flex()
                .gap(px(14.0))
                .child(
                    div()
                        .w(px(58.0))
                        .h_full()
                        .rounded(px(7.0))
                        .bg(rgb(0xE2E5EC)),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(9.0))
                        .child(
                            div()
                                .w_full()
                                .h(px(10.0))
                                .rounded(px(R_PILL))
                                .bg(rgb(0xD8DCE5)),
                        )
                        .child(
                            div()
                                .w(px(96.0))
                                .h(px(8.0))
                                .rounded(px(R_PILL))
                                .bg(rgb(0xE0E3EB)),
                        )
                        .child(
                            div()
                                .w(px(76.0))
                                .h(px(8.0))
                                .rounded(px(R_PILL))
                                .bg(rgb(0xE0E3EB)),
                        )
                        .child(
                            div()
                                .w(px(110.0))
                                .h(px(8.0))
                                .rounded(px(R_PILL))
                                .bg(rgb(0xE0E3EB)),
                        ),
                ),
        );

    div()
        .w(px(340.0))
        .h(px(184.0))
        .rounded(px(18.0))
        .bg(backdrop)
        .border_1()
        .border_color(if t.dark {
            rgba(0xFFFFFF22)
        } else {
            rgba(0x00000014)
        })
        .shadow(vec![BoxShadow {
            color: rgba(0x00000044).into(),
            offset: point(px(0.0), px(14.0)),
            blur_radius: px(28.0),
            spread_radius: px(0.0),
        }])
        .flex()
        .items_center()
        .justify_center()
        .child(mini_window)
        .into_any_element()
}

fn render_screen_icon_tile(t: &NomiTokens) -> AnyElement {
    div()
        .w(px(34.0))
        .h(px(34.0))
        .rounded(px(9.0))
        .bg(t.info_soft)
        .border_1()
        .border_color(t.border)
        .flex_shrink_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(2.0))
        .child(
            div()
                .w(px(16.0))
                .h(px(11.0))
                .rounded(px(3.0))
                .border_2()
                .border_color(t.info),
        )
        .child(div().w(px(8.0)).h(px(2.0)).rounded(px(1.0)).bg(t.info))
        .into_any_element()
}

fn render_accessibility_icon_tile(t: &NomiTokens) -> AnyElement {
    div()
        .w(px(34.0))
        .h(px(34.0))
        .rounded(px(9.0))
        .bg(t.info_soft)
        .border_1()
        .border_color(t.border)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(IconName::ArrowUp).size(px(15.0)).text_color(t.info))
        .into_any_element()
}

#[cfg(target_os = "macos")]
mod macos_overlay {
    use gpui::{
        div, point, prelude::*, px, relative, rgb, rgba, AnyElement, BoxShadow, Context,
        FontWeight, IntoElement, MouseButton, Render, Window,
    };
    use gpui_component::{Icon, IconName};
    use std::path::PathBuf;
    use std::time::Duration;

    use crate::ds::blocks::nv_mascot;
    use crate::ds::tokens::{CrewId, R_PILL, R_SM};
    use crate::permissions::{
        open_system_settings, probe_system_permissions, reveal_app_in_finder,
        start_macos_file_drag, sync_overlay_window_appearance_and_position, ComputerPermissionKind,
    };

    pub const PERMISSION_OVERLAY_WIDTH: f32 = 336.0;
    pub const PERMISSION_OVERLAY_HEIGHT: f32 = 520.0;

    pub struct PermissionGuideOverlay {
        pub kind: ComputerPermissionKind,
        pub app_path: PathBuf,
        pub drag_hint: Option<String>,
    }

    impl PermissionGuideOverlay {
        pub fn new(
            kind: ComputerPermissionKind,
            app_path: PathBuf,
            cx: &mut Context<Self>,
        ) -> Self {
            cx.spawn(async move |this, cx| {
                let mut tick: u32 = 0;
                loop {
                    let delay_ms = if tick < 10 { 300 } else { 1000 };
                    tick = tick.saturating_add(1);
                    cx.background_executor()
                        .timer(Duration::from_millis(delay_ms))
                        .await;
                    let (sr, ax) = probe_system_permissions();
                    let done = this.update(cx, |overlay, cx| {
                        sync_overlay_window_appearance_and_position(
                            PERMISSION_OVERLAY_WIDTH,
                            PERMISSION_OVERLAY_HEIGHT,
                        );
                        let granted = match overlay.kind {
                            ComputerPermissionKind::ScreenRecording => sr,
                            ComputerPermissionKind::Accessibility => ax,
                        };
                        if granted {
                            cx.notify();
                        }
                        granted
                    });
                    match done {
                        Ok(true) | Err(_) => break,
                        Ok(false) => {}
                    }
                }
            })
            .detach();

            Self {
                kind,
                app_path,
                drag_hint: None,
            }
        }
    }

impl Render for PermissionGuideOverlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (sr, ax) = probe_system_permissions();
        let granted = match self.kind {
            ComputerPermissionKind::ScreenRecording => sr,
            ComputerPermissionKind::Accessibility => ax,
        };
        if granted {
            window.remove_window();
        }

        let target_illustration = render_pointing_robot_illustration();

        let mut dotted_line = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .py(px(6.0));
        for _ in 0..26 {
            dotted_line = dotted_line.child(
                div()
                    .w(px(3.0))
                    .h(px(3.0))
                    .rounded(px(R_PILL))
                    .bg(rgba(0xFFFFFFCC))
                    .shadow(vec![BoxShadow {
                        color: rgba(0x00000099).into(),
                        offset: point(px(0.0), px(1.0)),
                        blur_radius: px(2.0),
                        spread_radius: px(0.0),
                    }]),
            );
        }

        let app_path_drag = self.app_path.clone();
        let drag_chip = div()
            .id("perm-overlay-drag-chip")
            .w(px(174.0))
            .h(px(40.0))
            .px(px(12.0))
            .rounded(px(11.0))
            .bg(rgba(0x282734F5))
            .border_1()
            .border_color(rgba(0x9E8CFF99))
            .shadow(vec![BoxShadow {
                color: rgba(0x00000077).into(),
                offset: point(px(0.0), px(8.0)),
                blur_radius: px(20.0),
                spread_radius: px(0.0),
            }])
            .cursor_grab()
            .flex()
            .items_center()
            .justify_between()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    let started = start_macos_file_drag(&app_path_drag);
                    if !started {
                        reveal_app_in_finder(&app_path_drag);
                        this.drag_hint =
                            Some("Revealed NomiBot in Finder — drag it into the list.".into());
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded(px(6.0))
                    .bg(rgba(0x3B3850FF))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(nv_mascot(CrewId::Nomi, 17.0)),
            )
            .child(
                div()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0xFFFFFF))
                    .child("NomiBot"),
            )
            .child(render_drag_grip());

        let kind = self.kind;
        let mut instruction_card = div()
            .w(px(306.0))
            .mt(px(20.0))
            .pt(px(30.0))
            .pb(px(18.0))
            .px(px(18.0))
            .rounded(px(16.0))
            .bg(rgba(0x1C1C22EE))
            .border_1()
            .border_color(rgba(0xFFFFFF24))
            .shadow(vec![BoxShadow {
                color: rgba(0x00000088).into(),
                offset: point(px(0.0), px(12.0)),
                blur_radius: px(28.0),
                spread_radius: px(0.0),
            }])
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .id("perm-overlay-reopen-settings")
                    .absolute()
                    .top(px(12.0))
                    .left(px(12.0))
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded(px(R_PILL))
                    .bg(rgba(0xFFFFFF12))
                    .hover(|s| s.bg(rgba(0xFFFFFF24)))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(move |_, _, _| {
                        open_system_settings(kind);
                    })
                    .child(
                        Icon::new(IconName::Settings)
                            .size(px(13.5))
                            .text_color(rgba(0xFFFFFFCC)),
                    ),
            )
            .child(
                div()
                    .id("perm-overlay-close")
                    .absolute()
                    .top(px(12.0))
                    .right(px(12.0))
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded(px(R_PILL))
                    .bg(rgba(0xFFFFFF12))
                    .hover(|s| s.bg(rgba(0xFFFFFF24)))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(|_, window, _| {
                        window.remove_window();
                    })
                    .child(
                        Icon::new(IconName::Close)
                            .size(px(13.5))
                            .text_color(rgba(0xFFFFFFCC)),
                    ),
            )
            .child(
                div()
                    .pt(px(8.0))
                    .text_size(px(14.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0xFFFFFF))
                    .child(self.kind.overlay_title()),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(relative(1.45))
                    .text_color(rgba(0xFFFFFFB8))
                    .text_center()
                    .child(self.kind.overlay_body()),
            );

        if let Some(hint) = &self.drag_hint {
            instruction_card = instruction_card.child(
                div()
                    .pt(px(4.0))
                    .text_size(px(11.0))
                    .text_color(rgb(0x7CE8B5))
                    .text_center()
                    .child(hint.clone()),
            );
        }

        div()
            .size_full()
            .bg(rgba(0x00000000))
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .pb(px(14.0))
            .child(target_illustration)
            .child(dotted_line)
            .child(
                div()
                    .relative()
                    .w(px(306.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(instruction_card)
                    .child(
                        div()
                            .absolute()
                            .top(px(0.0))
                            .left(px(66.0))
                            .child(drag_chip),
                    ),
            )
    }
}

fn render_pointing_robot_illustration() -> AnyElement {
    let cable = div()
        .w(px(46.0))
        .h(px(12.0))
        .rounded(px(6.0))
        .bg(rgb(0x3B3A46))
        .border_1()
        .border_color(rgba(0xFFFFFF22))
        .flex()
        .items_center()
        .justify_around()
        .px(px(4.0))
        .child(div().w(px(2.0)).h(px(8.0)).bg(rgba(0xFFFFFF28)))
        .child(div().w(px(2.0)).h(px(8.0)).bg(rgba(0xFFFFFF28)))
        .child(div().w(px(2.0)).h(px(8.0)).bg(rgba(0xFFFFFF28)))
        .child(div().w(px(2.0)).h(px(8.0)).bg(rgba(0xFFFFFF28)));

    let cuff = div()
        .w(px(10.0))
        .h(px(22.0))
        .rounded(px(3.0))
        .bg(rgb(0x8D74D6))
        .border_1()
        .border_color(rgba(0xFFFFFF35));

    let face_plate = div()
        .w(px(24.0))
        .h(px(24.0))
        .rounded(px(5.0))
        .bg(rgb(0xECEBF0))
        .border_1()
        .border_color(rgb(0x2B2A33))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(18.0))
                .h(px(16.0))
                .rounded(px(3.0))
                .bg(rgb(0x1E1D24))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(div().w(px(2.5)).h(px(4.0)).rounded(px(1.0)).bg(rgb(0xFFFFFF)))
                        .child(div().w(px(2.5)).h(px(4.0)).rounded(px(1.0)).bg(rgb(0xFFFFFF))),
                )
                .child(div().w(px(6.0)).h(px(2.0)).rounded(px(1.0)).bg(rgb(0x7CE8B5))),
        );

    let pointing_finger = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(2.0))
        .child(
            div()
                .w(px(26.0))
                .h(px(8.0))
                .rounded(px(4.0))
                .bg(rgb(0xF1F0F4))
                .border_1()
                .border_color(rgb(0x2B2A33)),
        )
        .child(
            div()
                .w(px(15.0))
                .h(px(6.0))
                .rounded(px(3.0))
                .bg(rgb(0xDDDCE3))
                .border_1()
                .border_color(rgb(0x2B2A33)),
        )
        .child(
            div()
                .w(px(13.0))
                .h(px(6.0))
                .rounded(px(3.0))
                .bg(rgb(0xD3D2DA))
                .border_1()
                .border_color(rgb(0x2B2A33)),
        );

    let robot_arm = div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .shadow(vec![BoxShadow {
            color: rgba(0x00000066).into(),
            offset: point(px(0.0), px(4.0)),
            blur_radius: px(10.0),
            spread_radius: px(0.0),
        }])
        .child(cable)
        .child(cuff)
        .child(face_plate)
        .child(pointing_finger);

    let target_tile = div()
        .w(px(42.0))
        .h(px(42.0))
        .rounded(px(11.0))
        .bg(rgba(0x2B2938EE))
        .border_1()
        .border_color(rgba(0xA493FFAA))
        .shadow(vec![BoxShadow {
            color: rgba(0x00000077).into(),
            offset: point(px(0.0), px(6.0)),
            blur_radius: px(16.0),
            spread_radius: px(0.0),
        }])
        .flex()
        .items_center()
        .justify_center()
        .child(nv_mascot(CrewId::Nomi, 26.0));

    // Align the target tile horizontally over the center dotted line by placing the robot arm to its left.
    div()
        .w(px(306.0))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(132.0))
                .pr(px(8.0))
                .flex()
                .justify_end()
                .child(robot_arm),
        )
        .child(target_tile)
        .child(div().w(px(132.0)))
        .into_any_element()
}

fn render_drag_grip() -> AnyElement {
    let dot = || {
        div()
            .w(px(2.5))
            .h(px(2.5))
            .rounded(px(R_SM))
            .bg(rgba(0xFFFFFF77))
    };
    div()
        .flex()
        .items_center()
        .gap(px(3.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(dot())
                .child(dot())
                .child(dot()),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(dot())
                .child(dot())
                .child(dot()),
        )
        .into_any_element()
}
}

#[cfg(target_os = "macos")]
pub use macos_overlay::{
    PermissionGuideOverlay, PERMISSION_OVERLAY_HEIGHT, PERMISSION_OVERLAY_WIDTH,
};
