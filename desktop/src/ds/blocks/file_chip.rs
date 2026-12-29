use gpui::{div, prelude::*, px, relative, AnyElement, Div, FontWeight, SharedString};
use gpui_component::{Icon, IconName};

use crate::ds::tokens::{NomiTokens, R_MD};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FileChipStatus {
    Uploading(f32),
    Ready,
    Failed,
    Warning,
    Rejected,
}

pub fn clamp_upload_progress(progress: f32) -> f32 {
    if progress.is_nan() {
        0.0
    } else {
        progress.clamp(0.0, 1.0)
    }
}

pub fn nv_file_chip(
    name: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    status: FileChipStatus,
    retry_btn: Option<AnyElement>,
    remove_btn: AnyElement,
    t: &NomiTokens,
) -> Div {
    let (icon, border, icon_fg) = match status {
        FileChipStatus::Uploading(_) => (IconName::LoaderCircle, t.border, t.accent_text),
        FileChipStatus::Ready => (IconName::File, t.border, t.text_2),
        FileChipStatus::Failed => (IconName::TriangleAlert, t.danger, t.danger),
        FileChipStatus::Warning => (IconName::TriangleAlert, t.warn, t.warn),
        FileChipStatus::Rejected => (IconName::CircleX, t.danger, t.danger),
    };

    let progress = match status {
        FileChipStatus::Uploading(p) => Some(clamp_upload_progress(p)),
        _ => None,
    };

    div()
        .relative()
        .max_w(px(260.0))
        .min_w_0()
        .overflow_hidden()
        .rounded(px(R_MD))
        .bg(t.surface_2)
        .border_1()
        .border_color(border)
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(9.0))
                .py(px(6.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(Icon::new(icon).size(px(13.0)).flex_shrink_0().text_color(icon_fg))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text)
                                .truncate()
                                .child(name.into()),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(t.text_3)
                                .truncate()
                                .child(detail.into()),
                        ),
                )
                .when_some(retry_btn, |d, btn| d.child(btn))
                .child(remove_btn),
        )
        .when_some(progress, |d, pct| {
            d.child(
                div()
                    .w_full()
                    .h(px(2.5))
                    .bg(t.bg)
                    .child(div().w(relative(pct)).h_full().bg(t.accent)),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_progress_clamps_safely() {
        assert_eq!(clamp_upload_progress(-0.4), 0.0);
        assert_eq!(clamp_upload_progress(0.64), 0.64);
        assert_eq!(clamp_upload_progress(1.9), 1.0);
        assert_eq!(clamp_upload_progress(f32::NAN), 0.0);
    }
}
