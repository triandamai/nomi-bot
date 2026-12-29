use gpui::{div, prelude::*, px, Context, FontWeight, IntoElement};
use gpui_component::scroll::ScrollableElement;
use gpui_component::IconName;

use crate::ds::blocks::{nv_state_banner, NvStateKind};
use crate::ds::primitives::{
    nv_badge, nv_button, nv_card, NvBadgeTone, NvButtonSize, NvButtonVariant, NvCardElevation,
    NvCardPadding,
};
use crate::ds::shells::nv_top_bar;
use crate::ds::tokens::{NomiTokens, TEXT_META};
use crate::NomiBotApp;

impl NomiBotApp {
    pub fn render_workflows_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = NomiTokens::for_mode(self.state.dark_mode);
        let wfs = self
            .state
            .workflows
            .as_ref()
            .map(|w| w.workflows.clone())
            .unwrap_or_default();

        let topbar = nv_top_bar(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child("Workflows")
                .into_any_element(),
            nv_button(
                "wf-add-btn",
                "New Workflow",
                NvButtonVariant::Primary,
                NvButtonSize::Sm,
                Some(IconName::Plus),
                None,
                &t,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.create_sample_workflow();
                cx.notify();
            }))
            .into_any_element(),
            true,
            &t,
        );

        let mut body = div()
            .w_full()
            .max_w(px(860.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0));

        if wfs.is_empty() {
            body = body.child(nv_state_banner(
                NvStateKind::Empty,
                "No workflows yet",
                Some("Chain crew members, scripts, and approval gates into repeatable multi-step pipelines.".into()),
                Some(
                    nv_button(
                        "wf-empty-new",
                        "Create sample workflow",
                        NvButtonVariant::Primary,
                        NvButtonSize::Sm,
                        Some(IconName::Plus),
                        None,
                        &t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.create_sample_workflow();
                        cx.notify();
                    }))
                    .into_any_element(),
                ),
                &t,
            ));
        } else {
            for wf in wfs {
                body = body.child(
                    nv_card(NvCardElevation::Flat, NvCardPadding::Md, &t)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(px(14.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(t.text)
                                                .child(wf.name),
                                        )
                                        .child(nv_badge(
                                            format!("v{}", wf.revision),
                                            NvBadgeTone::Accent,
                                            false,
                                            &t,
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_META))
                                        .text_color(t.text_3)
                                        .child(wf.description),
                                ),
                        )
                        .child(nv_badge(
                            format!("{} nodes · {} links", wf.nodes.len(), wf.edges.len()),
                            NvBadgeTone::Neutral,
                            false,
                            &t,
                        )),
                );
            }
        }

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .bg(t.bg)
            .flex()
            .flex_col()
            .child(topbar)
            .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(body))
    }
}
